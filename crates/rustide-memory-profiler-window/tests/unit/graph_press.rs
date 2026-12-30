//! Unit tests for [`GraphPress`].

use std::time::Duration;

use rustide_process_diagnostics::{ProcessDiagnosticsEvent, ProcessorShare, UsageMeasurement};
use rustide_user_interface::{SessionTime, TimeSpan};

use crate::{
    graph_press::{GraphPress, centered_at},
    memory_graph::MemoryGraph,
};

/// How wide an end of the frame is.
const HANDLE: f64 = 5.0;

/// Returns a graph 1,000 pixels wide of a program that has ended after 100 seconds, with the 20 seconds from the 40th on in view.
fn graph() -> MemoryGraph {
    let mut graph = MemoryGraph::new();
    graph.set_width(1_000.0);
    let usage = |seconds| UsageMeasurement { time: Duration::from_secs(seconds), private_bytes: 1, processor_share: ProcessorShare::new(0.0) };
    graph.take(&[ProcessDiagnosticsEvent::UsageMeasured(usage(0)), ProcessDiagnosticsEvent::UsageMeasured(usage(100))]);
    graph.stop();
    graph.show_stretch(TimeSpan::new(SessionTime::from_milliseconds(40_000.0), SessionTime::from_milliseconds(60_000.0)));
    graph
}

/// Returns whether `one` and `other` are the same time but for rounding.
fn is_near(one: SessionTime, other: f64) -> bool {
    (one.milliseconds() - other).abs() < 1.0
}

/// Covers MEMPROF-018: the frame can be taken in its middle and at both ends, and not beside it.
#[test]
fn in_strip_when_the_frame_is_pressed_should_tell_which_part_of_it() {
    // Arrange
    let shown = graph();
    let x_of = |seconds: f64| shown.strip().x_of(SessionTime::from_milliseconds(seconds * 1_000.0));

    // Act
    let places = [x_of(40.0), x_of(60.0), x_of(50.0), x_of(20.0), x_of(80.0)].map(|x| GraphPress::in_strip(&shown, x, HANDLE));

    // Assert
    assert!(matches!(places, [Some(GraphPress::End(_)), Some(GraphPress::End(_)), Some(GraphPress::Frame(_)), None, None]), "{places:?}");
}

/// Covers MEMPROF-018: an end that is pulled leaves the other one where it is, also beyond it.
#[test]
fn drag_to_when_an_end_is_pulled_should_keep_the_other_one() {
    // Arrange
    let shown = graph();
    let x_of = |seconds: f64| shown.strip().x_of(SessionTime::from_milliseconds(seconds * 1_000.0));
    let press = GraphPress::in_strip(&shown, x_of(60.0), HANDLE).expect("the end is there");

    // Act
    let [longer, beyond] = [80.0, 10.0].map(|seconds| press.drag_to(&shown, x_of(seconds)));

    // Assert
    assert!(is_near(longer.start(), 40_000.0) && is_near(longer.end(), 80_000.0), "{longer:?}");
    assert!(is_near(beyond.start(), 10_000.0) && is_near(beyond.end(), 40_000.0), "{beyond:?}");
}

/// Covers MEMPROF-018: the frame and the graph are moved without a change of their length, and a click beside the frame brings that time into the middle.
#[test]
fn drag_to_when_the_frame_or_the_graph_is_moved_should_keep_the_length() {
    // Arrange
    let shown = graph();
    let x_of = |seconds: f64| shown.strip().x_of(SessionTime::from_milliseconds(seconds * 1_000.0));
    let frame = GraphPress::in_strip(&shown, x_of(50.0), HANDLE).expect("the frame is there");

    // Act
    let moved = frame.drag_to(&shown, x_of(30.0));
    let before_the_session = frame.drag_to(&shown, -500.0);
    let pulled = GraphPress::Graph(shown.view().time_at(500.0)).drag_to(&shown, 750.0);
    let centered = centered_at(&shown, x_of(70.0));

    // Assert
    assert!(is_near(moved.start(), 20_000.0) && is_near(moved.end(), 40_000.0), "{moved:?}");
    assert!(is_near(before_the_session.start(), 0.0) && is_near(before_the_session.end(), 20_000.0), "{before_the_session:?}");
    assert!(is_near(pulled.start(), 35_000.0) && is_near(pulled.end(), 55_000.0), "{pulled:?}");
    assert!(is_near(centered.start(), 60_000.0) && is_near(centered.end(), 80_000.0), "{centered:?}");
}

/// Covers MEMPROF-090: a stretch goes from where the button was pressed to the pointer in either direction, and ends at the edges of the graph.
#[test]
fn drag_to_when_a_stretch_is_selected_should_end_at_the_pointer_or_at_the_edge() {
    // Arrange
    let shown = graph();
    let press = GraphPress::Stretch(SessionTime::from_milliseconds(50_000.0));

    // Act
    let stretches = [250.0, 750.0, 5_000.0].map(|x| press.drag_to(&shown, x));

    // Assert
    for (stretch, (start, end)) in stretches.into_iter().zip([(45_000.0, 50_000.0), (50_000.0, 55_000.0), (50_000.0, 60_000.0)]) {
        assert!(is_near(stretch.start(), start) && is_near(stretch.end(), end), "{stretch:?}");
    }
}
