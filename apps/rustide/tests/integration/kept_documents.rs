//! Integration tests for the documents that come back with a solution in the real program (specs/shell/solution-folder-state.md), with the text editor and the
//! page of the options window.

use std::{fs, path::Path, time::Duration};

use gpui::TestAppContext;
use rustide::{Workbench, main_window_bounds, start_desktop};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SolutionService, SolutionState, StateRegistry, WindowLayout, exit_rustide};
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
    open_solution(context, &workbench, files);
    Ok(workbench)
}

/// Opens the solution `files` in `workbench`, as a person does, and lets its documents come back.
fn open_solution(context: &TestAppContext, workbench: &Workbench, files: &SolutionOnDisk) {
    let load = files.load();
    context.update(|app| workbench.solution.update(app, |service, solution_context| service.open_load(load, solution_context)));
    context.run_until_parked();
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

/// Covers OUTSIDE-040 for documents that are open with a solution (SOLSTATE-020, SOLSTATE-029, SOLSTATE-030): one that had unsaved text when its solution
/// opened, as at the start of Rustide, and one that came back and was edited then. When another program has written the file meanwhile, saving asks and writes
/// nothing, as for any other document.
#[test]
fn save_when_the_file_of_a_document_that_came_back_was_changed_by_others_should_ask_and_write_nothing() {
    for is_exited in [false, true] {
        // Arrange
        let files = SolutionOnDisk::new();
        let path = files.write("Shop/notes.txt", "a line\n");
        let argument = path.to_string_lossy().into_owned();
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let first = TestAppContext::single();
        let workbench = start(&first, folder.path(), &files).expect("the desktop starts");
        run(&first, "file.open-file", &[("path", &argument)]);
        let second = TestAppContext::single();
        let context = if is_exited {
            first.update(exit_rustide);
            first.run_until_parked();
            start(&second, folder.path(), &files).expect("the desktop starts");
            run(&second, "editor.insert-text", &[("text", "mine ")]);
            files.write("Shop/notes.txt", "theirs\n");
            &second
        } else {
            run(&first, "editor.insert-text", &[("text", "mine ")]);
            first.update(|app| workbench.solution.update(app, SolutionService::close));
            files.write("Shop/notes.txt", "theirs\n");
            open_solution(&first, &workbench, &files);
            &first
        };
        let state = |name: &str| context.read(|app| StateRegistry::read(app, name)).unwrap_or_default();
        let document = || ["/documents/0/state/text", "/documents/0/isDirty"].map(|place| state("shell.documents").pointer(place).cloned());
        let unsaved = [Some(json!("mine a line\n")), Some(json!(true))];
        assert_eq!(document(), unsaved, "exited: {is_exited}");

        // Act
        run(context, "file.save", &[]);

        // Assert
        let question = state("shell.question");
        let kind = question.get("kind").and_then(Value::as_str).unwrap_or_default();
        assert!(kind.starts_with("documents.save-over-changes"), "exited: {is_exited}: {question}");
        assert!(question.to_string().contains("notes.txt"), "exited: {is_exited}: {question}");
        assert_eq!((document(), fs::read_to_string(&path).ok()), (unsaved, Some("theirs\n".to_owned())), "exited: {is_exited}");
    }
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

/// Covers COMPARE-016: a comparison of two files whose tab was kept open when Rustide was exited is there again with the next start.
#[test]
fn start_desktop_when_two_files_were_compared_should_bring_the_comparison_back() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [left, right] = [("Shop/old.txt", "one\ntwo\n"), ("Shop/new.txt", "one\nother\n")].map(|(name, text)| files.write(name, text));
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = TestAppContext::single();
    start(&first, folder.path(), &files).expect("the desktop starts");
    run(&first, "comparison.compare-files", &[("leftPath", &left.to_string_lossy()), ("rightPath", &right.to_string_lossy())]);
    let compared = |context: &TestAppContext| {
        context.executor().advance_clock(Duration::from_secs(1));
        context.run_until_parked();
        let state = context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default();
        ["/left/path", "/right/path", "/differenceCount"].map(|name| state.pointer(name).cloned().unwrap_or_default())
    };
    let before = compared(&first);
    run(&first, "window.keep-tab-open", &[]);
    first.update(exit_rustide);
    first.run_until_parked();

    // Act
    let second = TestAppContext::single();
    start(&second, folder.path(), &files).expect("the desktop starts");

    // Assert
    assert_eq!(before, [json!(left.to_string_lossy()), json!(right.to_string_lossy()), json!(1)]);
    assert_eq!(compared(&second), before);
}
