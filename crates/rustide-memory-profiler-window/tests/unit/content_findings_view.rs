//! Unit tests for how the overview draws what stands out in the texts and values of a snapshot.

use crate::{
    content_findings::ContentFinding,
    content_findings_view::DrawnFinding,
    numbers::{exact_size_text, size_text},
    view_commands::OPEN_EMPTY_ARRAYS,
};

/// Covers MEMPROF-008 and MEMPROF-067: how much memory a finding is about has a unit, and the text of its tooltip every digit.
#[test]
fn sum_text_when_the_writers_differ_should_have_a_unit_or_the_exact_bytes() {
    // Arrange
    let finding = DrawnFinding {
        finding: ContentFinding::EmptyArrays,
        command: OPEN_EMPTY_ARRAYS,
        selector: "memory-profiler-nearly-empty-arrays",
        explanation: "",
        size_words: "wasted by",
        size_heading: "Wasted",
        bytes: 200_056,
        object_count: 1,
        rows: Vec::new(),
        more: 0,
    };

    // Act
    let texts = [size_text, exact_size_text].map(|write| finding.sum_text(write));

    // Assert
    assert_eq!(texts, ["195.4 KB wasted by", "200,056 bytes wasted by"]);
}
