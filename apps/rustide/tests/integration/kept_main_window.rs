//! Integration tests for the size and place of the main window when the desktop app starts again (MAINWIN-051, DOCK-036, DOCK-053).

use std::{fs, path::Path, time::Duration};

use gpui::{AnyWindowHandle, Bounds, Pixels, TestAppContext, VisualTestContext, WindowVisibility, point, px, size};
use rustide::{main_window_bounds, start_desktop};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, WindowLayout, exit_rustide};
use serde_json::{Value, json};

use crate::workbench::git_that_reads_nothing;

/// The file that the layout is kept in.
const FILE: &str = "window-layout.json";

/// Longer than it takes until a change is written.
const LONG_ENOUGH: Duration = Duration::from_secs(5);

/// Starts the desktop app with the layout in `folder`, as the program does, and returns it with its main window.
///
/// # Errors
///
/// Returns why it could not be started.
fn start(folder: &Path) -> Result<(TestAppContext, AnyWindowHandle), String> {
    let context = TestAppContext::single();
    let started = context.update(|app| {
        WindowLayout::start(app, Some(folder.to_path_buf()));
        let bounds = main_window_bounds(app, false);
        start_desktop(app, None, &folder.join("endpoint.json"), bounds, git_that_reads_nothing())
    });
    started.map_err(|error| error.to_string())?;
    context.run_until_parked();
    let main = context.windows().first().copied().ok_or("the main window does not open")?;
    Ok((context, main))
}

/// Lets enough time pass for changes to be written.
fn settle(context: &TestAppContext) {
    context.run_until_parked();
    context.executor().advance_clock(LONG_ENOUGH);
    context.run_until_parked();
}

/// Returns the section of the main window in the file in `folder`, or null when there is none.
fn kept_in(folder: &Path) -> Value {
    let file: Value = fs::read(folder.join(FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    file.get("mainWindow").cloned().unwrap_or_default()
}

/// Returns where `window` is.
fn bounds_of(context: &TestAppContext, window: AnyWindowHandle) -> Bounds<Pixels> {
    VisualTestContext::from_window(window, context).update(|shown, _| shown.bounds())
}

/// Covers MAINWIN-051: what the user changes is kept in whole logical pixels, and the next start has it.
#[test]
fn start_desktop_when_the_main_window_was_resized_should_open_it_with_that_size_and_place() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (first, main) = start(folder.path()).expect("the desktop starts");
    let place = bounds_of(&first, main).origin;
    first.simulate_window_resize(main, size(px(1010.0), px(720.0)));
    settle(&first);
    let kept = kept_in(folder.path());

    // Act
    let (second, next) = start(folder.path()).expect("the desktop starts");

    // Assert
    assert_eq!((&kept["width"], &kept["height"], &kept["isMaximized"]), (&json!(1010), &json!(720), &json!(false)));
    assert!(kept["x"].is_i64() && kept["y"].is_i64() && kept["monitor"].is_string(), "{kept}");
    assert_eq!(bounds_of(&second, next), Bounds::new(place, size(px(1010.0), px(720.0))));
}

/// Covers MAINWIN-051: opening the window is no change, so a start and an exit write nothing.
#[test]
fn start_desktop_when_nothing_is_moved_should_write_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let (context, _main) = start(folder.path()).expect("the desktop starts");

    // Assert
    settle(&context);
    context.update(exit_rustide);
    settle(&context);
    assert!(!folder.path().join(FILE).exists());
}

/// Covers MAINWIN-051: a window that is minimized when Rustide ends opens as it was before that, whatever the system says about it meanwhile.
#[test]
fn start_desktop_when_the_main_window_was_minimized_should_open_it_as_it_was_before() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let place = json!({ "x": 100, "y": 60, "width": 1400, "height": 900, "isMaximized": false });
    fs::write(folder.path().join(FILE), json!({ "format": 1, "mainWindow": place }).to_string()).expect("the file can be written");
    let (first, main) = start(folder.path()).expect("the desktop starts");
    let at_first = bounds_of(&first, main);
    first.simulate_window_visibility_change(main, WindowVisibility::Hidden);
    first.simulate_window_resize(main, size(px(160.0), px(28.0)));
    settle(&first);
    first.update(exit_rustide);
    settle(&first);

    // Act
    let (second, next) = start(folder.path()).expect("the desktop starts");

    // Assert
    let expected = Bounds::new(point(px(100.0), px(60.0)), size(px(1400.0), px(900.0)));
    assert_eq!((at_first, bounds_of(&second, next)), (expected, expected));
}

/// Covers MAINWIN-051 and EXITING-013: the last change is there, also when Rustide ends right after it.
#[test]
fn exit_rustide_when_the_main_window_was_just_resized_should_write_it_first() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (context, main) = start(folder.path()).expect("the desktop starts");
    context.simulate_window_resize(main, size(px(1010.0), px(720.0)));
    context.run_until_parked();

    // Act
    context.update(exit_rustide);

    // Assert
    context.run_until_parked();
    assert_eq!(kept_in(folder.path())["width"], json!(1010));
}

/// Covers DOCK-036: Reset Window Layout leaves the main window as it is.
#[test]
fn reset_window_layout_when_run_should_leave_the_main_window_as_it_is() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (context, main) = start(folder.path()).expect("the desktop starts");
    context.simulate_window_resize(main, size(px(1010.0), px(720.0)));
    settle(&context);
    let before = (kept_in(folder.path()), bounds_of(&context, main));

    // Act
    let reset = context.update(|app| CommandDispatcher::run(CommandId::new("window.reset-window-layout"), &CommandArguments::default(), app));

    // Assert
    settle(&context);
    assert_eq!(reset, CommandOutcome::Completed);
    assert_eq!((kept_in(folder.path()), bounds_of(&context, main)), before);
    assert_eq!(before.0["width"], json!(1010));
}

/// Covers DOCK-053 and ADR 0008, point 3: one Rustide moves its window and another one a tool window, and both changes are kept.
#[test]
fn start_desktop_when_two_rustides_change_different_things_should_keep_both() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (first, main) = start(folder.path()).expect("the desktop starts");
    let (second, _) = start(folder.path()).expect("the desktop starts");
    let arguments = CommandArguments::default().with("toolWindow", "solution-explorer").with("target", "edge:left");

    // Act
    first.simulate_window_resize(main, size(px(1010.0), px(720.0)));
    settle(&first);
    let docked = second.update(|app| CommandDispatcher::run(CommandId::new("window.dock-tool-window"), &arguments, app));

    // Assert
    settle(&second);
    let file: Value = fs::read(folder.path().join(FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let first_pane = file.pointer("/toolWindows/docked/children/0/node/windows").cloned().unwrap_or_default();
    assert_eq!(docked, CommandOutcome::Completed);
    assert_eq!(file["mainWindow"]["width"], json!(1010));
    assert_eq!(first_pane.get(0), Some(&json!("solution-explorer")), "{file}");
}
