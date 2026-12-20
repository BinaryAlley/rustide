//! Integration tests for [`MainWindowPlace`] and for what [`WindowLayout`] says about the main window: its size and place after a restart (MAINWIN-051,
//! DOCK-051, DOCK-052, ADR 0008). Every file is in a temporary folder.

use std::{fs, io, path::Path};

use gpui::{Bounds, DisplayId, Pixels, TestAppContext, WindowBounds, point, px, size};
use rustide_user_interface::{FloatingBounds, MainWindowPlace, MonitorId, WindowLayout};
use serde_json::{Map, Value, json};
use tempfile::TempDir;

use crate::layout_shell::{BROKEN_FILE, FILE, LayoutShell, USUAL, file_in};

/// Returns the bounds from `x` and `y` on, `width` wide and `height` high.
fn bounds(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

/// Returns what the main window gets when nothing was kept: maximized, as at the first start.
fn first_start() -> WindowBounds {
    WindowBounds::Maximized(bounds(320.0, 140.0, 1280.0, 800.0))
}

/// Returns a temporary folder with a file that has the sections `main_window` and `tool_windows`, or only the one that is not null.
///
/// # Errors
///
/// Returns why the file could not be written.
fn folder_with(main_window: &Value, tool_windows: &Value) -> io::Result<TempDir> {
    let folder = tempfile::tempdir()?;
    let mut file = Map::new();
    file.insert("format".to_owned(), json!(1));
    for (name, section) in [("mainWindow", main_window), ("toolWindows", tool_windows)] {
        if !section.is_null() {
            file.insert(name.to_owned(), section.clone());
        }
    }
    fs::write(folder.path().join(FILE), Value::Object(file).to_string())?;
    Ok(folder)
}

/// Returns the bounds and the monitor that `shell` opens its main window with.
fn opened_with(shell: &LayoutShell) -> (WindowBounds, Option<DisplayId>) {
    shell.context.read(|app| WindowLayout::main_window_bounds(app, first_start()))
}

/// Starts Rustide with the layout in `folder` and returns what [`opened_with`] does, or `None` when it does not start.
fn start_with(folder: &Path) -> Option<(WindowBounds, Option<DisplayId>)> {
    LayoutShell::open(folder, &USUAL).ok().map(|shell| opened_with(&shell))
}

/// Covers MAINWIN-051: the first start opens the window maximized.
#[test]
fn main_window_bounds_when_nothing_was_kept_should_be_those_of_the_first_start() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let only_tool_windows = folder_with(&Value::Null, &json!({ "docked": { "kind": "documents" } })).expect("the file can be written");

    for (case, layout_folder) in [("no file", folder.path()), ("a file without the main window", only_tool_windows.path())] {
        // Act
        let opened = start_with(layout_folder);

        // Assert
        assert_eq!(opened.map(|(bounds, _)| bounds), Some(first_start()), "case: {case}");
    }
    let without = TestAppContext::single();
    assert_eq!(without.read(|app| WindowLayout::main_window_bounds(app, first_start()).0), first_start(), "nobody keeps a layout");
}

/// Covers MAINWIN-051: size, place and whether it was maximized. A maximized window knows the place that it has when it no longer is.
#[test]
fn main_window_bounds_when_they_were_kept_should_be_the_same_again() {
    // Arrange
    let primary = DisplayId::new(1);
    let cases = [
        ("maximized", json!(true), WindowBounds::Maximized(bounds(100.0, 60.0, 1400.0, 900.0))),
        ("not maximized", json!(false), WindowBounds::Windowed(bounds(100.0, 60.0, 1400.0, 900.0))),
    ];

    for (case, is_maximized, expected) in cases {
        let place = json!({ "x": 100, "y": 60, "width": 1400, "height": 900, "isMaximized": is_maximized });
        let folder = folder_with(&place, &Value::Null).expect("the file can be written");

        // Act
        let opened = start_with(folder.path());

        // Assert
        assert_eq!(opened, Some((expected, Some(primary))), "case: {case}");
    }
}

/// Covers MAINWIN-051 with DOCK-051: a place that cannot be reached any more is moved into the nearest monitor, also for a maximized window, which is maximized
/// there.
#[test]
fn main_window_bounds_when_the_monitor_is_gone_should_be_in_reach() {
    // Arrange
    let cases = [
        ("not maximized", json!(false), WindowBounds::Windowed(bounds(520.0, 180.0, 1400.0, 900.0))),
        ("maximized", json!(true), WindowBounds::Maximized(bounds(520.0, 180.0, 1400.0, 900.0))),
    ];

    for (case, is_maximized, expected) in cases {
        let place = json!({ "x": 5000, "y": 3000, "width": 1400, "height": 900, "monitor": "gone", "isMaximized": is_maximized });
        let folder = folder_with(&place, &Value::Null).expect("the file can be written");
        let before = fs::read(folder.path().join(FILE)).ok();

        // Act
        let opened = start_with(folder.path());

        // Assert
        assert_eq!(opened.map(|(bounds, _)| bounds), Some(expected), "case: {case}");
        assert_eq!(fs::read(folder.path().join(FILE)).ok(), before, "case: {case}: the stored place stays");
    }
}

/// Covers MAINWIN-051 with DOCK-051: where a program cannot choose places, only the size counts.
#[test]
fn main_window_bounds_when_only_the_size_was_kept_should_have_that_size() {
    // Arrange
    let folder = folder_with(&json!({ "width": 1400, "height": 900, "isMaximized": false }), &Value::Null).expect("the file can be written");

    for has_monitors in [true, false] {
        let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        if !has_monitors {
            shell.context.simulate_display_removed(DisplayId::new(1));
        }

        // Act
        let (opened, _) = opened_with(&shell);

        // Assert
        assert!(matches!(opened, WindowBounds::Windowed(found) if found.size == size(px(1400.0), px(900.0))), "{has_monitors}: {opened:?}");
    }
}

/// Covers MAINWIN-051 with DOCK-052: an impossible main window sets the whole file aside, with the tool windows.
#[test]
fn main_window_bounds_when_the_kept_ones_are_impossible_should_be_those_of_the_first_start() {
    // Arrange
    let default = LayoutShell::start(None, &USUAL).expect("the commands are new").layout();
    let cases = [
        ("no object", json!("maximized")),
        ("no width", json!({ "x": 1, "y": 2, "height": 900 })),
        ("no height", json!({ "x": 1, "y": 2, "width": 1400 })),
        ("a width of zero", json!({ "x": 1, "y": 2, "width": 0, "height": 900 })),
        ("a height below zero", json!({ "x": 1, "y": 2, "width": 1400, "height": -900 })),
        ("a width that is no number", json!({ "x": 1, "y": 2, "width": "1400", "height": 900 })),
    ];

    for (case, main_window) in cases {
        let folder = folder_with(&main_window, &json!({ "docked": { "kind": "documents" } })).expect("the file can be written");

        // Act
        let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");

        // Assert
        assert_eq!(opened_with(&shell).0, first_start(), "case: {case}");
        assert_eq!(shell.layout(), default, "case: {case}");
        assert_eq!(file_in(folder.path()), Value::Null, "case: {case}");
        assert!(folder.path().join(BROKEN_FILE).exists(), "case: {case}");
    }
}

/// Covers MAINWIN-051: the place is taken note of only while the window is neither maximized nor full screen, since some systems report the size of the
/// monitor then. Full screen changes nothing at all.
#[test]
fn after_when_the_window_changes_should_take_note_of_its_place_only_while_it_has_one_of_its_own() {
    // Arrange
    let place = |x: f32, is_maximized: bool, name: &str| MainWindowPlace {
        bounds: FloatingBounds { x, y: 60.0, width: 1400.0, height: 900.0 },
        monitor: Some(MonitorId::new(name)),
        is_maximized,
    };
    let own = bounds(300.0, 60.0, 1400.0, 900.0);
    let whole = bounds(0.0, 0.0, 1920.0, 1080.0);
    let cases = [
        ("the first time", None, WindowBounds::Windowed(own), place(300.0, false, "seen")),
        ("the first time, maximized", None, WindowBounds::Maximized(own), place(300.0, true, "seen")),
        ("moved", Some(place(100.0, false, "before")), WindowBounds::Windowed(own), place(300.0, false, "seen")),
        ("maximized", Some(place(100.0, false, "before")), WindowBounds::Maximized(whole), place(100.0, true, "before")),
        ("no longer maximized", Some(place(100.0, true, "before")), WindowBounds::Windowed(own), place(300.0, false, "seen")),
        ("full screen", Some(place(100.0, false, "before")), WindowBounds::Fullscreen(whole), place(100.0, false, "before")),
        ("full screen after it was maximized", Some(place(100.0, true, "before")), WindowBounds::Fullscreen(whole), place(100.0, true, "before")),
    ];

    for (case, before, seen, expected) in cases {
        // Act
        let after = MainWindowPlace::after(before.as_ref(), seen, Some(MonitorId::new("seen")));

        // Assert
        assert_eq!(after, expected, "case: {case}");
    }
}
