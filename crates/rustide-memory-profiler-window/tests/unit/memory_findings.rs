//! Unit tests for [`MemoryFindings`].

use rustide_user_interface::SessionTime;

use crate::memory_findings::{FindingKind, MemoryFindings};

/// The bytes of a megabyte.
const MEGABYTE: u64 = 1_024 * 1_024;

/// Returns a time in milliseconds.
fn at(milliseconds: f64) -> SessionTime {
    SessionTime::from_milliseconds(milliseconds)
}

/// Returns the kind, the start and the end of each finding.
fn found(findings: &MemoryFindings) -> Vec<(FindingKind, u64, u64)> {
    findings.found().iter().map(|finding| (finding.kind, finding.span.start().whole_milliseconds(), finding.span.end().whole_milliseconds())).collect()
}

/// Covers MEMPROF-027: collections that take more than three of ten seconds are found, once for as long as it goes on.
#[test]
fn add_pause_when_collections_take_long_should_find_one_stretch() {
    // Arrange
    let mut findings = MemoryFindings::default();

    // Act
    findings.add_pause(at(2_000.0), 1_500.0);
    let at_first = findings.found().len();
    findings.add_pause(at(5_000.0), 1_600.0);
    findings.add_pause(at(8_000.0), 1_600.0);

    // Assert
    assert_eq!((at_first, found(&findings)), (0, vec![(FindingKind::LongCollections, 500, 8_000)]));
}

/// Covers MEMPROF-027: the same time spread over a longer stretch is nothing.
#[test]
fn add_pause_when_collections_are_far_apart_should_find_nothing() {
    let mut findings = MemoryFindings::default();
    for time in [0.0, 20_000.0, 40_000.0] {
        findings.add_pause(at(time), 2_900.0);
    }
    assert_eq!(found(&findings), []);
}

/// Covers MEMPROF-027: twice the size and 50 MB more within ten seconds are fast; one of both, or a longer time, is not.
#[test]
fn add_large_when_large_objects_grow_should_find_only_fast_growth() {
    let cases = [
        ([(0.0, 40), (9_000.0, 100)], true),
        ([(0.0, 10), (9_000.0, 50)], false),
        ([(0.0, 400), (9_000.0, 500)], false),
        ([(0.0, 40), (11_000.0, 100)], false),
    ];
    for (sizes, is_found) in cases {
        // Arrange
        let mut findings = MemoryFindings::default();

        // Act
        for (time, megabytes) in sizes {
            findings.add_large(at(time), megabytes * MEGABYTE);
        }

        // Assert
        assert_eq!(!findings.found().is_empty(), is_found, "{sizes:?}");
    }
}

/// Covers MEMPROF-029: hours of trouble do not fill the memory.
#[test]
fn add_large_when_there_is_no_end_of_growth_should_keep_a_limited_number() {
    let mut findings = MemoryFindings::default();
    for round in 0..3_000_u32 {
        let start = f64::from(round) * 60_000.0;
        findings.add_large(at(start), 10 * MEGABYTE);
        findings.add_large(at(start + 1_000.0), 100 * MEGABYTE);
    }
    assert!((1..3_000).contains(&findings.found().len()));
}
