//! Integration tests for going from a message or an entry to a file that is not there, in the [`Workbench`] with the real text editor.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_user_interface::{ErrorListService, OutputService};
use rustide_workspace::{EntryPlace, ErrorListEntry, FilePlace, HostLaunchOptions, OutputEntry, OutputMessage, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::workbench::{git_that_reads_nothing, open_solution_in};

/// Goes to the first line of the chosen output.
const GO_TO_MESSAGE: &str = "output.go-to-message";

/// Opens an entry of the Error List.
const OPEN_ENTRY: &str = "error-list.open-entry";

/// Returns the state `state`, as an agent reads it, or null when it cannot be read.
fn read_state(context: &TestAppContext, state: &str) -> Value {
    match context.update(|app| answer_request(AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }, app)) {
        AutomationResponse::State { value, .. } => value,
        AutomationResponse::Commands { .. } | AutomationResponse::CommandRun { .. } | AutomationResponse::States { .. } | AutomationResponse::Error { .. } => {
            Value::Null
        }
    }
}

/// Runs `command` with one argument, as an agent does, and returns whether it completed. What it started in the background has not run yet.
fn run(context: &TestAppContext, command: &str, name: &str, value: &str) -> bool {
    let request = AutomationRequest::RunCommand { command: command.to_owned(), arguments: [(name.to_owned(), value.to_owned())].into_iter().collect() };
    let response = context.update(|app| answer_request(request, app));
    matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } })
}

/// Returns the application with an empty solution open in the file's folder, a message in the chosen output and an entry in the Error List, both at line 30,
/// column 4 of the file at `path`, and the entry's id.
fn application_with_places_in(path: &Path) -> Result<(TestAppContext, String), String> {
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
    open_solution_in(&context, &workbench, path.parent().unwrap_or(path))?;
    let output = context.update(|app| OutputService::register(app, "Example")).map_err(str::to_owned)?;
    let source = context.update(|app| ErrorListService::source(app, "Example")).map_err(str::to_owned)?;
    let place = FilePlace { path: path.to_path_buf(), line: 30, column: Some(4) };
    let message = OutputMessage { severity: Severity::Error, place: Some(place) };
    output.append([OutputEntry { text: "broken".to_owned(), project_number: None, message: Some(message) }]);
    source.add(ErrorListEntry {
        severity: Severity::Error,
        code: None,
        description: "broken".to_owned(),
        project: None,
        place: Some(EntryPlace { path: path.to_path_buf(), start: Some(SourcePosition { line: 30, column: Some(4) }), end: None }),
        tool: None,
        help_address: None,
        explanation: None,
    });
    source.publish();
    context.run_until_parked();
    context.executor().advance_clock(Duration::from_secs(1));
    context.run_until_parked();
    let id = read_state(&context, "error-list.entries").pointer("/entries/0/id").map_or_else(String::new, Value::to_string);
    Ok((context, id))
}

/// Covers OUTPUT-052 and ERRORLIST-026: the document opens, says why its file could not be read, and the place it was opened for changes nothing, also when
/// it is opened again.
#[test]
fn answer_request_when_the_file_of_a_place_is_gone_should_open_a_document_that_says_why() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Gone.txt");
    let (context, id) = application_with_places_in(&path).expect("the application can be set up");

    for (command, name, value) in [(GO_TO_MESSAGE, "line", "0"), (OPEN_ENTRY, "entry", id.as_str()), (GO_TO_MESSAGE, "line", "0")] {
        // Act
        let has_completed = run(&context, command, name, value);
        context.run_until_parked();

        // Assert
        assert!(has_completed, "{command} did not complete");
        let state = read_state(&context, "shell.documents");
        let documents = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let [document] = documents.as_slice() else { panic!("{command}: not one document is open: {state}") };
        assert_eq!(document.pointer("/state/path"), Some(&json!(path)), "{command}: {document}");
        assert_eq!(document.pointer("/state/status"), Some(&json!("failed")), "{command}: {document}");
        let reason = document.pointer("/state/error").and_then(Value::as_str).unwrap_or_default();
        assert!(reason.contains("Gone.txt"), "{command}: the document does not say which file could not be read: {document}");
    }
}

/// Covers OUTPUT-052 and AGENTS.md rule 24: what the disk holds while the command runs decides nothing. The file appears after the command has returned and
/// before the editor reads it, which the test's executor does only when told to, and is then read like any other.
#[test]
fn answer_request_when_the_file_appears_after_the_command_should_open_it_at_the_place() {
    // Arrange
    for (command, name) in [(GO_TO_MESSAGE, "line"), (OPEN_ENTRY, "entry")] {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Late.txt");
        let (context, id) = application_with_places_in(&path).expect("the application can be set up");

        // Act
        let has_completed = run(&context, command, name, if command == OPEN_ENTRY { &id } else { "0" });
        fs::write(&path, "some text\n".repeat(50)).expect("the file can be written");
        context.run_until_parked();

        // Assert
        assert!(has_completed, "{command} did not complete");
        let documents = read_state(&context, "shell.documents");
        assert_eq!(documents.pointer("/documents/0/state/status"), Some(&json!("ready")), "{command}: {documents}");
        assert_eq!(documents.pointer("/documents/0/state/caret"), Some(&json!({ "line": 30, "character": 4 })), "{command}: {documents}");
    }
}
