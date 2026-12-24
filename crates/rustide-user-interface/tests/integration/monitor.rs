//! Integration tests for [`Monitor`] and for the monitor on which a floating tool window opens: the one where it was dropped (DOCK-043), or the nearest one
//! when its title bar could not be reached there (DOCK-051).
//!
//! The monitors of gpui's headless windows are all at the same place, so what depends on their places is tested with lists of monitors.

use gpui::{App, AppContext as _, Bounds, DisplayId, TestAppContext, WindowBounds, point, px, size};
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, DockArea, DockLayout, DockSide, DocumentWell, FLOAT, FloatingBounds, FloatingGroup, Monitor, MonitorId, floating_window_options,
    place_on_monitor, reachable_place,
};
use serde_json::json;

use crate::docking::{EXPLORER, docked_tool_windows};

/// Returns the monitor `number`, called `name`, that shows the logical pixels from `x` and `y` on, `width` wide and `height` high.
fn monitor(number: u64, name: &str, (x, y, width, height): (f32, f32, f32, f32), scale_factor: f32) -> Monitor {
    let usable = Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
    Monitor { id: MonitorId::new(name), display: DisplayId::new(number), usable, scale_factor }
}

/// How high the title bar of a floating window is in these tests.
const TITLE_HEIGHT: f32 = 24.0;

/// Returns a monitor without scaling, and one of the same size at its right.
fn side_by_side() -> Vec<Monitor> {
    vec![monitor(1, "first", (0.0, 0.0, 1920.0, 1080.0), 1.0), monitor(2, "second", (1920.0, 0.0, 1920.0, 1080.0), 1.0)]
}

/// Returns a monitor without scaling, and at its right one of 2560 times 1440 pixels on which everything is one and a half times as large. Each has logical
/// pixels of its own, so that the numbers of the two overlap.
fn differently_scaled() -> Vec<Monitor> {
    vec![monitor(1, "first", (0.0, 0.0, 1920.0, 1080.0), 1.0), monitor(2, "second", (1280.0, 0.0, 2560.0 / 1.5, 960.0), 1.5)]
}

/// Returns the place with its upper left corner at `x` and `y`.
const fn place(x: f32, y: f32, width: f32, height: f32) -> FloatingBounds {
    FloatingBounds { x, y, width, height }
}

/// Returns the floating group of one tool window at `bounds` on `on_monitor`, or `None` when the layout does not let it float.
fn floating(bounds: FloatingBounds, on_monitor: Option<&str>) -> Option<FloatingGroup> {
    let mut layout = DockLayout::new(0.25);
    layout.add(EXPLORER, DockSide::Right);
    layout.float(EXPLORER, bounds).ok()?;
    let group = layout.floating().first()?.clone();
    Some(FloatingGroup { monitor: on_monitor.map(MonitorId::new), ..group })
}

/// Returns whether `one` and `other` are the same place, apart from rounding.
fn is_near(one: FloatingBounds, other: FloatingBounds) -> bool {
    [one.x - other.x, one.y - other.y, one.width - other.width, one.height - other.height].into_iter().all(|difference| difference.abs() < 0.01)
}

/// Covers DOCK-043: a window belongs to the monitor that its middle is on. The place is the one that this monitor counts.
#[test]
fn place_on_monitor_when_a_window_is_dropped_should_name_the_monitor_under_its_middle() {
    // Arrange
    let above_and_left = vec![monitor(1, "first", (0.0, 0.0, 1920.0, 1080.0), 1.0), monitor(2, "second", (-2560.0, -400.0, 2560.0, 1440.0), 1.0)];
    let cases = [
        ("on the first", side_by_side(), place(200.0, 150.0, 538.0, 569.0), "first"),
        ("on the second", side_by_side(), place(2100.0, 140.0, 538.0, 569.0), "second"),
        ("mostly on the first", side_by_side(), place(1500.0, 140.0, 538.0, 569.0), "first"),
        ("mostly on the second", side_by_side(), place(1800.0, 140.0, 538.0, 569.0), "second"),
        ("left of and above the first", above_and_left, place(-1000.0, -300.0, 538.0, 569.0), "second"),
        ("with its middle below the second", side_by_side(), place(2500.0, 1000.0, 538.0, 569.0), "second"),
    ];

    for (case, monitors, dropped, expected) in cases {
        // Act
        let placed = place_on_monitor(dropped, 1.0, &monitors);

        // Assert
        assert_eq!(placed, Some((MonitorId::new(expected), dropped)), "case: {case}");
    }
}

/// Covers DOCK-043: the main window counts in its own logical pixels, the monitor where the window is dropped in others. The window keeps its size in logical
/// pixels.
#[test]
fn place_on_monitor_when_the_monitors_are_scaled_differently_should_give_the_place_in_the_pixels_of_that_monitor() {
    // Arrange
    let cases = [
        ("from the first to the second", 1.0, place(2520.0, 150.0, 500.0, 400.0), "second", place(1680.0, 100.0, 500.0, 400.0)),
        ("from the second to the first", 1.5, place(200.0, 100.0, 500.0, 400.0), "first", place(300.0, 150.0, 500.0, 400.0)),
        ("on the first, where the second has the same numbers", 1.0, place(1300.0, 100.0, 500.0, 400.0), "first", place(1300.0, 100.0, 500.0, 400.0)),
        ("on the second, where the first has the same numbers", 1.5, place(1300.0, 100.0, 500.0, 400.0), "second", place(1300.0, 100.0, 500.0, 400.0)),
    ];

    for (case, scale_factor, dropped, name, expected) in cases {
        // Act
        let placed = place_on_monitor(dropped, scale_factor, &differently_scaled());

        // Assert
        let is_expected = placed.as_ref().is_some_and(|(id, bounds)| *id == MonitorId::new(name) && is_near(*bounds, expected));
        assert!(is_expected, "case: {case}, {placed:?} instead of {expected:?} on {name}");
    }
}

#[test]
fn place_on_monitor_when_no_monitor_is_known_should_give_none() {
    // Act
    let placed = place_on_monitor(place(200.0, 150.0, 538.0, 569.0), 1.0, &[]);

    // Assert
    assert_eq!(placed, None);
}

/// Covers DOCK-043: gpui opens a window on the first monitor, at a place of its own choice, unless it is told the monitor that the place is on.
#[test]
fn floating_window_options_when_the_window_is_on_another_monitor_should_open_it_there() {
    // Arrange
    let context = TestAppContext::single();
    let second = place(2100.0, 140.0, 538.0, 569.0);
    let shared = place(1300.0, 100.0, 500.0, 400.0);
    let cases = [
        ("the monitor is known", side_by_side(), floating(second, Some("second")), Some(DisplayId::new(2))),
        ("only the place is known", side_by_side(), floating(second, None), Some(DisplayId::new(2))),
        ("the monitor is not there any more", side_by_side(), floating(second, Some("third")), Some(DisplayId::new(2))),
        ("the place is on two monitors, and one of them is named", differently_scaled(), floating(shared, Some("second")), Some(DisplayId::new(2))),
        ("the place is on two monitors, and the other one is named", differently_scaled(), floating(shared, Some("first")), Some(DisplayId::new(1))),
        ("it is on the first monitor", side_by_side(), floating(place(200.0, 150.0, 538.0, 569.0), None), Some(DisplayId::new(1))),
        ("no monitor is known", Vec::new(), floating(second, Some("second")), None),
    ];

    for (case, monitors, floats, expected) in cases {
        let group = floats.expect("the explorer floats");

        // Act
        let options = context.read(|app| floating_window_options(&group, true, &monitors, app));

        // Assert
        let FloatingBounds { x, y, width, height } = group.bounds;
        let wanted = WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), size(px(width), px(height))));
        assert_eq!(options.display_id, expected, "case: {case}");
        assert_eq!(options.window_bounds, Some(wanted), "case: {case}");
    }
}

#[test]
fn floating_window_options_when_the_user_works_elsewhere_should_not_take_the_focus() {
    // Arrange
    let context = TestAppContext::single();
    let group = floating(place(2100.0, 140.0, 538.0, 569.0), None).expect("the explorer floats");

    for is_in_front in [true, false] {
        // Act
        let options = context.read(|app| floating_window_options(&group, is_in_front, &side_by_side(), app));

        // Assert
        assert_eq!(options.focus, is_in_front);
    }
}

#[test]
fn all_when_called_should_name_each_monitor_as_the_system_does() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let monitors = context.read(Monitor::all);

    // Assert
    let displays = context.read(App::displays);
    let expected: Vec<_> = displays
        .iter()
        .map(|display| (display.uuid().map_or_else(|error| error.to_string(), |uuid| uuid.to_string()), display.id(), display.visible_bounds()))
        .collect();
    let found: Vec<_> = monitors.iter().map(|monitor| (monitor.id.as_str().to_owned(), monitor.display, monitor.usable)).collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found, expected);
}

/// Covers DOCK-043 for agents: they can name a monitor. One that is not there is refused, instead of opening the window somewhere else.
#[test]
fn float_when_a_monitor_is_named_should_keep_it_or_refuse_one_that_is_not_there() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let known = context.read(Monitor::all).first().map(|monitor| monitor.id.clone()).expect("there is a monitor");
    let float_on = |name: &str| {
        let arguments = CommandArguments::default().with("toolWindow", "explorer").with("x", "300").with("y", "200").with("monitor", name);
        context.update(|app| CommandDispatcher::run(FLOAT, &arguments, app))
    };
    let monitors = || context.read(|app| docking.read(app).layout().floating().iter().map(|group| group.monitor.clone()).collect::<Vec<_>>());

    // Act
    let refused = float_on("no such monitor");
    let after_the_refusal = monitors();
    let floated = float_on(known.as_str());

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("no such monitor")), "{refused:?}");
    assert_eq!(after_the_refusal, [], "it stays docked");
    assert_eq!(floated, CommandOutcome::Completed);
    assert_eq!(monitors(), [Some(known)]);
}

/// Covers DOCK-043 and DOCK-051: wherever the window came from, the layout knows its monitor once the user has changed it there.
#[test]
fn render_when_a_floating_window_is_resized_should_take_note_of_its_monitor() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let area_docking = docking.clone();
    let (_area, window) =
        context.add_window_view(move |window, area_context| DockArea::new(area_docking, area_context.new(|_| DocumentWell::new()), window, area_context));
    let before = window.windows();
    window.update(|_, app| CommandDispatcher::run(FLOAT, &CommandArguments::default().with("toolWindow", "explorer"), app));
    window.run_until_parked();
    let opened = window.windows().into_iter().find(|handle| !before.contains(handle)).expect("the tool window has a window of its own");

    // Act
    window.simulate_window_resize(opened, size(px(700.0), px(610.0)));
    window.run_until_parked();

    // Assert
    let (known, kept, shown) = window.update(|_, app| {
        let layout = docking.read(app).layout();
        let kept = layout.floating().first().map(|group| (group.monitor.clone(), group.bounds.width));
        let shown = layout.to_json().pointer("/floating/0/monitor").cloned();
        (Monitor::all(app).first().map(|monitor| monitor.id.clone()), kept, shown)
    });
    assert!(known.is_some());
    assert_eq!(shown, known.as_ref().map(|id| json!(id.as_str())), "agents see it, too");
    assert_eq!(kept, Some((known, 700.0)));
}

/// Covers DOCK-051: the whole height of the title bar and 64 pixels of its width are enough on one monitor, and the place stays as it is then.
#[test]
fn reachable_place_when_the_title_bar_can_be_reached_should_keep_the_place() {
    // Arrange
    let below_a_bar = vec![monitor(1, "first", (0.0, 40.0, 1920.0, 1000.0), 1.0)];
    let cases = [
        ("in the middle", side_by_side(), "first", place(200.0, 150.0, 538.0, 569.0), "first"),
        ("in a corner", side_by_side(), "first", place(0.0, 0.0, 538.0, 569.0), "first"),
        ("over the left edge, with 64 pixels left", side_by_side(), "first", place(-474.0, 150.0, 538.0, 569.0), "first"),
        ("over the right edge, with 64 pixels left", side_by_side(), "second", place(3776.0, 150.0, 538.0, 569.0), "second"),
        ("over the lower edge, with the title bar left", side_by_side(), "first", place(200.0, 1056.0, 538.0, 569.0), "first"),
        ("just below what the system uses", below_a_bar, "first", place(200.0, 40.0, 538.0, 569.0), "first"),
        ("larger than the monitor", side_by_side(), "first", place(-10.0, 0.0, 2500.0, 2000.0), "first"),
        ("where both monitors have the numbers", differently_scaled(), "second", place(1300.0, 100.0, 500.0, 400.0), "second"),
        ("on a monitor that is gone, where another one is", side_by_side(), "third", place(2100.0, 140.0, 538.0, 569.0), "second"),
    ];

    for (case, monitors, on_monitor, stored, expected) in cases {
        // Act
        let reached = reachable_place(stored, Some(&MonitorId::new(on_monitor)), TITLE_HEIGHT, &monitors);

        // Assert
        assert_eq!(reached, Some((MonitorId::new(expected), stored)), "case: {case}");
    }
}

/// Covers DOCK-051: otherwise the window moves the shortest way until it is wholly inside the part of the nearest monitor that windows can use, and shrinks
/// when it does not fit there.
#[test]
fn reachable_place_when_the_title_bar_cannot_be_reached_should_move_the_window_inside_the_nearest_monitor() {
    // Arrange
    let below_a_bar = vec![monitor(1, "first", (0.0, 40.0, 1920.0, 1000.0), 1.0)];
    let cases = [
        ("over the left edge, with 63 pixels left", side_by_side(), place(-475.0, 150.0, 538.0, 569.0), "first", place(0.0, 150.0, 538.0, 569.0)),
        ("over the right edge, with 63 pixels left", side_by_side(), place(3777.0, 150.0, 538.0, 569.0), "second", place(3302.0, 150.0, 538.0, 569.0)),
        ("with a part of the title bar over the upper edge", side_by_side(), place(200.0, -1.0, 538.0, 569.0), "first", place(200.0, 0.0, 538.0, 569.0)),
        ("with a part of the title bar over the lower edge", side_by_side(), place(200.0, 1057.0, 538.0, 569.0), "first", place(200.0, 511.0, 538.0, 569.0)),
        ("under a bar of the system", below_a_bar, place(200.0, 20.0, 538.0, 569.0), "first", place(200.0, 40.0, 538.0, 569.0)),
        ("far at the right", side_by_side(), place(9000.0, 150.0, 538.0, 569.0), "second", place(3302.0, 150.0, 538.0, 569.0)),
        ("far at the left and below", side_by_side(), place(-9000.0, 5000.0, 538.0, 569.0), "first", place(0.0, 511.0, 538.0, 569.0)),
        ("too large", side_by_side(), place(-9000.0, 150.0, 2500.0, 2000.0), "first", place(0.0, 0.0, 1920.0, 1080.0)),
        ("too wide", side_by_side(), place(-9000.0, 150.0, 2500.0, 300.0), "first", place(0.0, 150.0, 1920.0, 300.0)),
    ];

    for (case, monitors, stored, name, expected) in cases {
        // Act
        let reached = reachable_place(stored, None, TITLE_HEIGHT, &monitors);

        // Assert
        assert_eq!(reached, Some((MonitorId::new(name), expected)), "case: {case}");
    }
}

/// Covers DOCK-051: without a monitor, as where programs cannot choose places, there is nothing to move a window to.
#[test]
fn reachable_place_when_no_monitor_is_known_should_give_none() {
    // Act
    let reached = reachable_place(place(200.0, 150.0, 538.0, 569.0), Some(&MonitorId::new("first")), TITLE_HEIGHT, &[]);

    // Assert
    assert_eq!(reached, None);
}
