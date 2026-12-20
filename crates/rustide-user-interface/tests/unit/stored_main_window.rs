//! Unit tests for [`StoredMainWindow`].

use gpui::{TestAppContext, WindowBounds, point, px, size};
use serde_json::{Value, json};

use crate::{FloatingBounds, MainWindowPlace, Monitor, MonitorId, stored_main_window::StoredMainWindow, window_placing::to_bounds};

/// Where the content of a window opens that the tests do not move.
const SHOWN: FloatingBounds = FloatingBounds { x: 7.0, y: 8.0, width: 900.0, height: 700.0 };

/// Covers ADR 0008: `isMaximized` is always there, so that a person who reads the file sees it, and need not be when it is read.
#[test]
fn new_when_a_place_is_kept_should_give_the_section_that_gives_the_place_again() {
    for is_maximized in [false, true] {
        // Arrange
        let place = MainWindowPlace { bounds: SHOWN, monitor: Some(MonitorId::new("second")), is_maximized };

        // Act
        let section = serde_json::to_value(StoredMainWindow::new(&place, true)).expect("a place is JSON");

        // Assert
        assert_eq!(section, json!({ "x": 7, "y": 8, "width": 900, "height": 700, "monitor": "second", "isMaximized": is_maximized }));
        assert_eq!(StoredMainWindow::read(&section).map(|stored| stored.main_window_place(to_bounds(FloatingBounds { x: 1.0, ..SHOWN }))), Ok(place));
    }
}

#[test]
fn main_window_place_when_only_the_size_was_kept_should_be_where_the_window_opens() {
    // Arrange
    let stored = StoredMainWindow::read(&json!({ "width": 400, "height": 300 })).expect("the size is there");

    // Act
    let place = stored.main_window_place(to_bounds(SHOWN));

    // Assert
    assert_eq!(place, MainWindowPlace { bounds: FloatingBounds { width: 400.0, height: 300.0, ..SHOWN }, monitor: None, is_maximized: false });
}

/// Covers MAINWIN-051 with DOCK-051: a place that is too large for every monitor fits afterwards, and one of which only the size is known opens in the middle.
#[test]
fn opening_when_the_window_cannot_be_where_it_was_should_be_wholly_on_a_monitor() {
    // Arrange
    let context = TestAppContext::single();
    let usable = context.read(Monitor::all).first().map(|monitor| monitor.usable).expect("there is a monitor");
    let cases: [(&str, Value); 3] = [
        ("too large", json!({ "x": -9000, "y": 20, "width": 9000, "height": 9000 })),
        ("above", json!({ "x": 10, "y": -2000, "width": 900, "height": 700 })),
        ("only the size", json!({ "width": 900, "height": 700 })),
    ];

    for (case, section) in cases {
        let stored = StoredMainWindow::read(&section).expect("the place can be");

        // Act
        let opening = context.read(|app| stored.opening(app));

        // Assert
        let bounds = opening.bounds.get_bounds();
        assert_eq!(usable.union(&bounds), usable, "case: {case}, {bounds:?}");
        assert_eq!(opening.monitor.is_some(), section.get("x").is_some(), "case: {case}");
    }
    let reachable = StoredMainWindow::read(&json!({ "x": 100, "y": 60, "width": 900, "height": 700, "isMaximized": true })).expect("the place can be");
    let opening = context.read(|app| reachable.opening(app)).bounds;
    assert!(matches!(opening, WindowBounds::Maximized(bounds) if bounds.origin == point(px(100.0), px(60.0)) && bounds.size == size(px(900.0), px(700.0))));
}
