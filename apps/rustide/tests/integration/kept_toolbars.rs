//! Integration tests for which toolbars are shown when the desktop app starts again (MENUBAR-054, DOCK-036, DOCK-050, DOCK-052, DOCK-053).

use std::{fs, path::Path, time::Duration};

use gpui::TestAppContext;
use rustide::{main_window_bounds, start_desktop};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry, WindowLayout, exit_rustide};
use serde_json::{Value, json};

use crate::workbench::git_that_reads_nothing;

/// The file that the layout is kept in.
const FILE: &str = "window-layout.json";

/// Longer than it takes until a change is written.
const LONG_ENOUGH: Duration = Duration::from_secs(5);

/// Shows and hides the toolbar Standard.
const STANDARD: &str = "view.toolbar-standard";

/// Starts the desktop app with the layout in `folder`, as the program does.
///
/// # Errors
///
/// Returns why it could not be started.
fn start(folder: &Path) -> Result<TestAppContext, String> {
    let context = TestAppContext::single();
    let started = context.update(|app| {
        WindowLayout::start(app, Some(folder.to_path_buf()));
        let bounds = main_window_bounds(app, false);
        start_desktop(app, None, &folder.join("endpoint.json"), bounds, git_that_reads_nothing())
    });
    started.map_err(|error| error.to_string())?;
    context.run_until_parked();
    Ok(context)
}

/// Lets enough time pass for changes to be written.
fn settle(context: &TestAppContext) {
    context.run_until_parked();
    context.executor().advance_clock(LONG_ENOUGH);
    context.run_until_parked();
}

/// Runs the command `id` without arguments.
fn run(context: &TestAppContext, id: &'static str) -> CommandOutcome {
    context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app))
}

/// Returns whether the toolbar row has buttons.
fn has_buttons(context: &TestAppContext) -> bool {
    let toolbar = context.read(|app| StateRegistry::read(app, "shell.toolbar")).unwrap_or_default();
    toolbar.as_array().is_some_and(|entries| !entries.is_empty())
}

/// Returns the layout in `folder`, or null when there is none.
fn kept_in(folder: &Path) -> Value {
    fs::read(folder.join(FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Covers MENUBAR-054 with DOCK-049: a toolbar that was hidden stays hidden after a restart, and one that was shown again stays shown.
#[test]
fn start_desktop_when_a_toolbar_was_hidden_should_leave_it_hidden_until_it_is_shown_again() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let mut seen = Vec::new();

    // Act
    for _ in 0..3 {
        let context = start(folder.path()).expect("the desktop starts");
        seen.push(has_buttons(&context));
        run(&context, STANDARD);
        settle(&context);
    }

    // Assert
    assert_eq!(seen, [true, false, true]);
}

/// Covers MENUBAR-054 and EXITING-013: the last change is there, also when Rustide ends right after it.
#[test]
fn exit_rustide_when_a_toolbar_was_just_hidden_should_write_it_first() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = start(folder.path()).expect("the desktop starts");
    run(&context, STANDARD);

    // Act
    context.update(exit_rustide);

    // Assert
    context.run_until_parked();
    assert_eq!(kept_in(folder.path())["toolbars"], json!({ "hidden": [STANDARD] }));
}

/// Covers MENUBAR-054 and DOCK-036: Reset Window Layout shows every toolbar again, now and after a restart.
#[test]
fn reset_window_layout_when_a_toolbar_is_hidden_should_show_it_again() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = start(folder.path()).expect("the desktop starts");
    run(&first, STANDARD);
    settle(&first);
    let was_shown = has_buttons(&first);

    // Act
    let outcome = run(&first, "window.reset-window-layout");

    // Assert
    settle(&first);
    let second = start(folder.path()).expect("the desktop starts");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!([was_shown, has_buttons(&first), has_buttons(&second)], [false, true, true]);
}

/// Covers MENUBAR-054 with DOCK-050: a toolbar that nobody brings any more stays in the file when another one changes.
#[test]
fn start_desktop_when_the_file_names_an_unknown_toolbar_should_keep_its_name() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let stored = json!({ "format": 1, "toolbars": { "hidden": ["test.toolbar-gone"] } });
    fs::write(folder.path().join(FILE), stored.to_string()).expect("the file can be written");
    let context = start(folder.path()).expect("the desktop starts");
    let is_standard_shown = has_buttons(&context);

    // Act
    run(&context, STANDARD);

    // Assert
    settle(&context);
    assert!(is_standard_shown);
    assert_eq!(kept_in(folder.path())["toolbars"], json!({ "hidden": ["test.toolbar-gone", STANDARD] }));
}

/// Covers DOCK-052: a file whose toolbars make no sense is set aside, and Rustide starts with the default layout.
#[test]
fn start_desktop_when_the_toolbars_in_the_file_cannot_be_should_set_the_file_aside() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(folder.path().join(FILE), json!({ "format": 1, "toolbars": { "hidden": STANDARD } }).to_string()).expect("the file can be written");

    // Act
    let context = start(folder.path()).expect("the desktop starts");

    // Assert
    assert!(has_buttons(&context));
    assert_eq!((folder.path().join(FILE).exists(), folder.path().join("window-layout.broken.json").exists()), (false, true));
}

/// Covers DOCK-053: a start and an exit in which no toolbar is hidden or shown write nothing about them.
#[test]
fn exit_rustide_when_no_toolbar_was_changed_should_write_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = start(folder.path()).expect("the desktop starts");

    // Act
    context.update(exit_rustide);

    // Assert
    settle(&context);
    assert_eq!(kept_in(folder.path()), Value::Null);
}
