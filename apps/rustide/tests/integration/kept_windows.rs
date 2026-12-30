//! Integration tests for what the windows show that comes back with a solution in the real program (specs/shell/solution-folder-state.md, SOLSTATE-040 to
//! SOLSTATE-047).

use std::path::Path;

use gpui::TestAppContext;
use rustide::{main_window_bounds, start_desktop};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SolutionState, StateRegistry, WindowLayout, exit_rustide};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::workbench::git_that_reads_nothing;

/// Starts the desktop app with its settings in `folder` and opens the solution `files`, as a person does.
///
/// # Errors
///
/// Returns why it could not be started.
fn start(folder: &Path, files: &SolutionOnDisk) -> Result<TestAppContext, String> {
    let context = TestAppContext::single();
    let started = context.update(|app| {
        WindowLayout::start(app, Some(folder.to_path_buf()));
        SolutionState::start(app, Some(files.key_folder()));
        let bounds = main_window_bounds(app, false);
        start_desktop(app, None, &folder.join("endpoint.json"), bounds, git_that_reads_nothing())
    });
    let workbench = started.map_err(|error| error.to_string())?;
    context.run_until_parked();
    let load = files.load();
    context.update(|app| workbench.solution.update(app, |service, solution_context| service.open_load(load, solution_context)));
    context.run_until_parked();
    Ok(context)
}

/// Runs the command `id` with the argument `name`, as a person, and lets what it started settle.
fn run(context: &TestAppContext, id: &'static str, (name, value): (&'static str, &str)) {
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default().with(name, value), app));
    context.run_until_parked();
    assert_eq!(outcome, CommandOutcome::Completed, "command: {id}");
}

/// Returns whether each folder of the Bookmarks window is open, top down.
fn open_folders(context: &TestAppContext) -> Vec<bool> {
    let window = context.read(|app| StateRegistry::read(app, "bookmarks.window")).unwrap_or_default();
    let rows = window.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter().filter_map(|row| row.get("isExpanded").and_then(Value::as_bool)).collect()
}

/// Covers SOLSTATE-043 and SOLSTATE-045: the real program remembers what a window shows when it is exited, and brings it back with the next start.
#[test]
fn start_desktop_when_a_window_was_changed_should_show_it_as_it_was() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = start(folder.path(), &files).expect("the desktop starts");
    for name in ["Later", "Now"] {
        run(&first, "bookmarks.new-folder", ("name", name));
    }
    run(&first, "bookmarks.toggle-folder", ("folder", "Later"));
    let before = open_folders(&first);
    first.update(exit_rustide);
    first.run_until_parked();

    // Act
    let second = start(folder.path(), &files).expect("the desktop starts");

    // Assert
    assert_eq!(before, [false, true]);
    assert_eq!(open_folders(&second), before);
}
