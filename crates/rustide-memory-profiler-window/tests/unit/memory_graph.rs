//! Unit tests for [`MemoryGraph`].

use std::time::Duration;

use rustide_process_diagnostics::{HeapFact, HeapSizes, ProcessDiagnosticsEvent, ProcessorShare, UsageMeasurement};
use rustide_user_interface::{SessionTime, TimeSpan};

use crate::{
    memory_area::{AreaSizes, MemoryArea},
    memory_graph::{MemoryGraph, round_scale},
};

/// The bytes of a megabyte.
const MEGABYTE: u64 = 1_024 * 1_024;

/// Returns what the operating system tells `milliseconds` after the start.
fn usage(milliseconds: u64, private_bytes: u64) -> ProcessDiagnosticsEvent {
    let time = Duration::from_millis(milliseconds);
    ProcessDiagnosticsEvent::UsageMeasured(UsageMeasurement { time, private_bytes, processor_share: ProcessorShare::new(0.0) })
}

/// Returns what the runtime tells `milliseconds` after the start.
fn told(milliseconds: u64, fact: HeapFact) -> ProcessDiagnosticsEvent {
    ProcessDiagnosticsEvent::HeapTold { time: Duration::from_millis(milliseconds), fact }
}

/// Returns a graph 1,000 pixels wide of a program that has run for `seconds` and was measured four times in each.
fn graph_of(seconds: u64) -> MemoryGraph {
    let mut graph = MemoryGraph::new();
    graph.set_width(1_000.0);
    for quarter in 0..seconds.saturating_mul(4) {
        graph.take(&[usage(quarter.saturating_mul(250), 100 * MEGABYTE)]);
    }
    graph
}

/// Returns the stretch from `start` to `end` in milliseconds.
fn stretch(start: f64, end: f64) -> TimeSpan {
    TimeSpan::new(SessionTime::from_milliseconds(start), SessionTime::from_milliseconds(end))
}

/// Covers MEMPROF-018: the graph follows the program, stands still for whoever looks at an earlier time, and follows again when the end comes into view.
#[test]
fn take_when_the_user_looks_at_an_earlier_time_should_stand_still() {
    // Arrange
    let mut graph = graph_of(300);
    let follows_at_first = graph.view().is_following() && graph.view().end() >= graph.now();

    // Act
    graph.show_stretch(stretch(10_000.0, 20_000.0));
    graph.take(&[usage(300_000, 100 * MEGABYTE)]);
    let start = graph.view().start();
    graph.show_stretch(stretch(290_000.0, 310_000.0));

    // Assert
    assert!(follows_at_first && graph.view().is_following(), "{:?}", graph.view());
    assert_eq!(start.whole_milliseconds(), 10_000);
}

/// Covers MEMPROF-018: after the end of the program every part can still be looked at, and nothing follows.
#[test]
fn stop_when_the_program_has_ended_should_leave_the_graph_as_it_is() {
    // Arrange
    let mut graph = graph_of(300);

    // Act
    graph.stop();
    graph.show_stretch(stretch(290_000.0, 310_000.0));
    let is_following = graph.view().is_following();
    graph.show_whole();
    let whole = (graph.view().start(), graph.view().end() >= graph.now());
    graph.zoom(Some(SessionTime::from_milliseconds(1_000.0)), 0.1);
    graph.follow();

    // Assert
    assert_eq!((is_following, whole), (false, (SessionTime::default(), true)));
    assert!(graph.view().end() >= graph.now() && !graph.is_running());
}

/// Covers MEMPROF-018 and MEMPROF-029: the strip always has the whole time, and hours draw no more points than the graph has room for.
#[test]
fn drawn_times_when_the_program_ran_for_hours_should_be_limited_by_the_width() {
    // Arrange
    let mut graph = graph_of(4 * 3_600);

    // Act
    graph.show_whole();

    // Assert
    let drawn = graph.drawn_times().len();
    assert!((100..=2_004).contains(&drawn), "{drawn}");
    assert!(graph.strip().is_whole() && graph.strip().end() >= graph.now());
}

/// Covers MEMPROF-022: without unmanaged memory the scale is that of the heap.
#[test]
fn toggle_unmanaged_when_the_heap_is_small_should_make_it_larger() {
    // Arrange
    let mut graph = graph_of(10);
    graph.take(&[told(9_800, HeapFact::Measured(HeapSizes { large: 3 * MEGABYTE, ..HeapSizes::default() }))]);
    let before = graph.scale();

    // Act
    graph.toggle_unmanaged();

    // Assert
    assert!(graph.scale() < before, "{before} {}", graph.scale());
    assert!(!graph.areas().any(|area| area == MemoryArea::Unmanaged));
}

/// Covers MEMPROF-022: the legend has the sizes at the pointer, and the present ones without it.
#[test]
fn legend_sizes_when_the_pointer_is_over_the_graph_should_be_those_of_that_time() {
    // Arrange
    let mut graph = MemoryGraph::new();
    let at_first = graph.legend_sizes();
    graph.take(&[usage(0, 10), usage(1_000, 30)]);

    // Act
    let present = graph.legend_sizes().map(AreaSizes::total);
    graph.point_at(Some(SessionTime::default()));
    let pointed = graph.legend_sizes().map(AreaSizes::total);

    // Assert
    assert_eq!((at_first, present, pointed), (None, Some(30), Some(10)));
}

/// Covers MEMPROF-021: the scale is a round number with some room.
#[test]
fn round_scale_when_there_is_a_highest_value_should_have_room_above_it() {
    let megabytes = |number: f64| number * 1_024.0 * 1_024.0;
    let scales = [0.0, 0.9, 1.0, 1.9, 4.0, 4.9, 99.0].map(|highest| round_scale(megabytes(highest)));
    assert_eq!(scales, [1.0, 1.0, 2.0, 2.0, 5.0, 10.0, 200.0].map(megabytes));
}
