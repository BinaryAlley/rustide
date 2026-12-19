//! Integration tests for the end of the desktop app: no process stays behind that nobody sees (EXITING-001, EXITING-002).

use std::fs;

use gpui::{AnyWindowHandle, TestAppContext, VisualContext as _};
use rustide::{main_window_bounds, start_desktop};
use rustide_git::GitServiceOptions;
use rustide_user_interface::{ExitProgress, exit_progress};

/// Starts the desktop app with nothing open and returns its main window.
///
/// # Errors
///
/// Returns why it could not be started.
fn start(context: &TestAppContext) -> Result<AnyWindowHandle, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let endpoint_file = folder.path().join("endpoint.json");
    context
        .update(|app| {
            let bounds = main_window_bounds(app, false);
            start_desktop(app, None, &endpoint_file, bounds, GitServiceOptions::for_installed_git(None))
        })
        .map_err(|error| error.to_string())?;
    context.run_until_parked();
    fs::remove_file(&endpoint_file).map_err(|error| error.to_string())?;
    context.windows().first().copied().ok_or_else(|| "no window opened".to_owned())
}

/// Covers EXITING-001: the main window can also go away without anybody having asked whether it may, such as when the operating system destroys it.
#[test]
fn start_desktop_when_the_main_window_is_gone_should_exit() {
    // Arrange
    let mut context = TestAppContext::single();
    let main = start(&context).expect("the desktop starts");
    let before = context.read(exit_progress);

    // Act
    main.update(&mut context, |_, window, _| window.remove_window()).expect("the window is open");
    context.run_until_parked();

    // Assert
    assert_eq!((before, context.read(exit_progress)), (ExitProgress::Running, ExitProgress::Ended));
}

/// Another window that closes ends nothing.
#[test]
fn start_desktop_when_another_window_closes_should_go_on() {
    // Arrange
    let mut context = TestAppContext::single();
    start(&context).expect("the desktop starts");
    let other = context.add_empty_window().window_handle();

    // Act
    other.update(&mut context, |_, window, _| window.remove_window()).expect("the window is open");
    context.run_until_parked();

    // Assert
    assert_eq!((context.read(exit_progress), context.windows().len()), (ExitProgress::Running, 1));
}
