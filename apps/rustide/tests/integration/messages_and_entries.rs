//! Integration tests for the outputs and the Error List in the [`Workbench`]: an agent goes from a message to its line in the text editor.

use std::{fs, path::PathBuf, time::Duration};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_user_interface::{ErrorListService, OutputService};
use rustide_workspace::{EntryPlace, ErrorListEntry, FilePlace, HostLaunchOptions, OutputEntry, OutputMessage, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::workbench::git_that_reads_nothing;

/// Returns the state `state`, as an agent reads it, or null when it cannot be read.
fn read_state(context: &TestAppContext, state: &str) -> Value {
    match context.update(|app| answer_request(AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }, app)) {
        AutomationResponse::State { value, .. } => value,
        AutomationResponse::Commands { .. } | AutomationResponse::CommandRun { .. } | AutomationResponse::States { .. } | AutomationResponse::Error { .. } => {
            Value::Null
        }
    }
}

/// Covers OUTPUT-050, ERRORLIST-026, BUILDBASE-005 and AGENTS.md rule 62: the file is not open yet, so the caret waits for it to load; the other command finds
/// it open. Going backward afterwards shows that each was a jump.
#[test]
fn answer_request_when_an_agent_goes_to_a_message_and_an_entry_should_put_the_caret_there() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Notes.txt");
    fs::write(&path, "é𝄞 text\n".repeat(50)).expect("the file can be written");
    let (output, source) = context
        .update(|app| Ok::<_, &'static str>((OutputService::register(app, "Example")?, ErrorListService::source(app, "Example")?)))
        .expect("nothing else has these names");
    let place = FilePlace { path: path.clone(), line: 30, column: Some(4) };
    output.append([OutputEntry {
        text: "broken".to_owned(),
        project_number: Some(1),
        message: Some(OutputMessage { severity: Severity::Error, place: Some(place) }),
    }]);
    source.add(ErrorListEntry {
        severity: Severity::Error,
        code: None,
        description: "broken too".to_owned(),
        project: None,
        place: Some(EntryPlace { path, start: Some(SourcePosition { line: 10, column: None }), end: None }),
        tool: None,
        help_address: None,
    });
    source.publish();
    context.run_until_parked();
    context.executor().advance_clock(Duration::from_secs(1));
    let id = read_state(&context, "error-list.entries").pointer("/entries/0/id").map_or_default(Value::to_string);
    let steps = [
        ("output.go-to-message", vec![("line", "0")], json!({ "line": 30, "character": 3 })),
        ("error-list.open-entry", vec![("entry", id.as_str())], json!({ "line": 10, "character": 1 })),
        ("view.navigate-backward", Vec::new(), json!({ "line": 30, "character": 3 })),
    ];

    for (command, pairs, expected) in steps {
        let arguments = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();

        // Act
        let outcome = context.update(|app| answer_request(AutomationRequest::RunCommand { command: command.to_owned(), arguments }, app));
        context.run_until_parked();

        // Assert
        assert!(matches!(outcome, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{command}: {outcome:?}");
        let documents = read_state(&context, "shell.documents");
        assert_eq!(documents.pointer("/documents/0/state/caret"), Some(&expected), "{command}: {documents}");
    }
}
