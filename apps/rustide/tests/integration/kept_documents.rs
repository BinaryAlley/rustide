//! Integration tests for the documents that come back with a solution in the real program (specs/shell/solution-folder-state.md), with the text editor and the
//! page of the options window.

use std::path::Path;

use gpui::TestAppContext;
use rustide::{Workbench, main_window_bounds, start_desktop};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SolutionState, StateRegistry, WindowLayout, exit_rustide};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{edit_shell::EditShell, workbench::git_that_reads_nothing};

/// The setting that lets documents come back (SOLSTATE-050).
const REOPEN: &str = "documents.reopen-with-solution";

/// Starts the desktop app with its settings in `folder` and opens the solution `files`, as a person does.
///
/// # Errors
///
/// Returns why it could not be started.
fn start(context: &TestAppContext, folder: &Path, files: &SolutionOnDisk) -> Result<Workbench, String> {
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
    Ok(workbench)
}

/// Runs the command `id` with `arguments`, as a person, and lets what it started settle.
fn run(context: &TestAppContext, id: &'static str, arguments: &[(&'static str, &str)]) {
    let all = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new(id), &all, app));
    context.run_until_parked();
    assert_eq!(outcome, CommandOutcome::Completed, "command: {id}");
}

/// Returns what a user sees of each open document, in tab order: its file, whether it is the active one, its caret and its first line in view.
fn documents(context: &TestAppContext) -> Vec<[Value; 4]> {
    let state = context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    let all = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter()
        .map(|document| ["/path", "/isActive", "/state/caret", "/state/firstVisibleLine"].map(|name| document.pointer(name).cloned().unwrap_or_default()))
        .collect()
}

/// Covers SOLSTATE-020, SOLSTATE-021, SOLSTATE-024, SOLSTATE-027 and SOLSTATE-051 with the text editor: Rustide is exited with a solution open, and with the
/// next start its documents are there, the active one with its caret and its first line in view.
#[test]
fn start_desktop_when_documents_were_open_with_the_solution_should_bring_them_back() {
    // Arrange
    let files = SolutionOnDisk::new();
    let text = "a line\n".repeat(400);
    let paths = ["Shop/notes.txt", "Outside/plan.txt"].map(|name| files.write(name, &text).to_string_lossy().into_owned());
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = TestAppContext::single();
    start(&first, folder.path(), &files).expect("the desktop starts");
    for path in &paths {
        run(&first, "file.open-file", &[("path", path)]);
    }
    run(&first, "edit.go-to-line", &[("line", "300")]);
    let before = documents(&first);
    first.update(exit_rustide);
    first.run_until_parked();

    // Act
    let second = TestAppContext::single();
    start(&second, folder.path(), &files).expect("the desktop starts");

    // Assert
    let [_, is_active, caret, first_line] = before.first().cloned().unwrap_or_default();
    assert_eq!((before.len(), is_active, caret.get("line")), (2, json!(true), Some(&json!(300))));
    assert!(first_line.as_u64().is_some_and(|line| line > 1), "the document was scrolled: {first_line}");
    assert_eq!(documents(&second), before);
}

/// Covers SOLSTATE-050 and OPTPROJ-001: the check box is on the page where a user looks for it, on at first, and switches the setting off and on again.
#[test]
fn options_window_when_reopening_is_switched_should_change_the_setting() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let open = || {
        shell.run("tools.options", &[]);
        shell.run("options.select-page", &[("page", "projects-and-solutions.general")])
    };
    let shown = || {
        let items = shell.state("options.window").get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
        items.into_iter().find(|item| item.get("setting") == Some(&json!(REOPEN))).unwrap_or_default()
    };
    open();
    let at_first = shown();

    for value in [false, true] {
        // Act
        shell.run("options.set-value", &[("setting", REOPEN), ("value", &value.to_string())]);
        shell.run("options.accept", &[]);
        open();

        // Assert
        assert_eq!(shown().get("value"), Some(&json!(value)));
    }
    assert_eq!((at_first.get("label"), at_first.get("value")), (Some(&json!("Reopen documents on solution load")), Some(&json!(true))));
}
