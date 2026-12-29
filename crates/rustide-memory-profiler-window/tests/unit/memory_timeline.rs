//! Unit tests for [`MemoryTimeline`].

use std::time::Duration;

use rustide_process_diagnostics::{
    CollectedGeneration, EndedCollection, GarbageCollection, HeapFact, HeapSizes, ProcessDiagnosticsEvent, ProcessorShare, UsageMeasurement,
};
use rustide_user_interface::{SessionTime, TimeView};

use crate::memory_timeline::MemoryTimeline;

/// The sizes that the runtime tells.
const SIZES: HeapSizes = HeapSizes { generations: [10, 20, 30], large: 40, pinned: 5 };
/// Returns what the operating system tells `milliseconds` after the start.
fn usage(milliseconds: u64, private_bytes: u64) -> ProcessDiagnosticsEvent {
    let time = Duration::from_millis(milliseconds);
    ProcessDiagnosticsEvent::UsageMeasured(UsageMeasurement { time, private_bytes, processor_share: ProcessorShare::new(0.0) })
}

/// Returns what the runtime tells `milliseconds` after the start.
fn told(milliseconds: u64, fact: HeapFact) -> ProcessDiagnosticsEvent {
    ProcessDiagnosticsEvent::HeapTold { time: Duration::from_millis(milliseconds), fact }
}

/// Returns the beginning of the collection `number` of all generations.
fn began(milliseconds: u64, number: u32) -> ProcessDiagnosticsEvent {
    let time = Duration::from_millis(milliseconds);
    ProcessDiagnosticsEvent::GarbageCollected(GarbageCollection { time, number, generation: CollectedGeneration::Two })
}

/// Returns the end of the collection `number`, which took `took` milliseconds.
fn ended(milliseconds: u64, number: u32, took: u64) -> ProcessDiagnosticsEvent {
    told(milliseconds, HeapFact::Ended(EndedCollection { number, took: Duration::from_millis(took), is_background: false }))
}

/// Returns the time line after `events`.
fn after(events: &[ProcessDiagnosticsEvent]) -> MemoryTimeline {
    let mut timeline = MemoryTimeline::new();
    for event in events {
        timeline.take(event);
    }
    timeline
}

/// Covers MEMPROF-021 and MEMPROF-023: the areas from below, where unmanaged is what is left of the private bytes.
#[test]
fn take_when_sizes_and_private_bytes_come_should_divide_them_into_areas() {
    let timeline = after(&[usage(0, 200), told(10, HeapFact::Measured(SIZES)), told(20, HeapFact::Allocated(7))]);
    assert_eq!(timeline.present().0, [45, 30, 20, 10, 7, 88]);
}

/// Covers MEMPROF-023: a collection begins the count of what was allocated anew, and from the first on the counters say nothing of the sizes.
#[test]
fn take_when_a_collection_has_told_sizes_should_not_go_by_the_counters_any_more() {
    // Arrange
    let other = HeapSizes { large: 1, ..HeapSizes::default() };
    let mut timeline = after(&[told(0, HeapFact::Counted(other)), told(1, HeapFact::Allocated(9))]);
    let counted = timeline.present().0;

    // Act
    for event in [told(2, HeapFact::Measured(SIZES)), told(3, HeapFact::Counted(other))] {
        timeline.take(&event);
    }

    // Assert
    assert_eq!((counted, timeline.present().0), ([1, 0, 0, 0, 9, 0], [45, 30, 20, 10, 0, 0]));
}

/// Covers MEMPROF-022: the sizes of an earlier moment are those that were true then, and nothing is made up beyond what was measured.
#[test]
fn sizes_at_when_the_time_was_measured_should_tell_what_was_then() {
    // Arrange
    let timeline = after(&[usage(0, 100), told(1_000, HeapFact::Measured(SIZES)), usage(2_000, 500)]);
    let sizes = |time: f64| timeline.sizes_at(SessionTime::from_milliseconds(time)).map(|sizes| sizes.0);

    // Act
    let (first, last, beyond) = (sizes(0.0), sizes(2_000.0), sizes(9_000.0));

    // Assert
    assert_eq!((first, last, beyond), (Some([0, 0, 0, 0, 0, 100]), Some([45, 30, 20, 10, 0, 395]), None));
}

/// Covers MEMPROF-029 and MEMPROF-124: sizes that no computer has and times that go back are left out.
#[test]
fn take_when_a_number_cannot_be_true_should_leave_it_out() {
    let timeline =
        after(&[usage(5_000, 100), usage(6_000, u64::MAX), usage(4_000, 300), told(5_000, HeapFact::Allocated(1)), told(1, HeapFact::Allocated(50))]);
    assert_eq!((timeline.present().0, timeline.now()), ([0, 0, 0, 0, 1, 99], SessionTime::from_milliseconds(5_000.0)));
}

/// Covers MEMPROF-029: a stretch without numbers is a gap.
#[test]
fn tops_when_nothing_was_told_for_long_should_have_a_gap() {
    let timeline = after(&[usage(0, 100), usage(500, 100), usage(9_000, 100), usage(9_500, 100)]);
    let runs: Vec<usize> = timeline.tops().map(|(_, series)| series.runs(&TimeView::default()).len()).collect();
    assert_eq!(runs, [2; 6]);
}

/// Covers MEMPROF-021 and MEMPROF-029: a collection is marked from its beginning on for as long as it took, and an end without a beginning is left out.
#[test]
fn take_when_a_collection_ends_should_mark_it_if_it_has_begun() {
    // Arrange
    let events = [began(1_000, 7), ended(1_250, 7, 250), ended(1_300, 7, 250), ended(1_400, 8, 10)];

    // Act
    let timeline = after(&events);

    // Assert
    let marks = timeline.collections().drawn(&TimeView::default());
    let shown: Vec<_> = marks.iter().map(|mark| (mark.time.whole_milliseconds(), mark.generation, mark.took)).collect();
    assert_eq!((timeline.collections().count(), shown), (1, vec![(1_000, 2, 250.0)]));
}

/// Covers MEMPROF-029: beginnings without an end do not pile up.
#[test]
fn take_when_collections_never_end_should_forget_the_oldest() {
    let mut events: Vec<ProcessDiagnosticsEvent> = (0..1_000).map(|number| began(u64::from(number), number)).collect();
    events.extend([ended(2_000, 0, 1), ended(2_001, 999, 1)]);
    assert_eq!(after(&events).collections().count(), 1);
}
