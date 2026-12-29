//! Integration tests for the outputs and the Error List in the [`Workbench`]: an agent goes from a message to its line in the text editor.

use std::{fs, path::PathBuf, time::Duration};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, ErrorListService, OutputService};
use rustide_workspace::{EntryPlace, ErrorListEntry, FilePlace, HostLaunchOptions, OutputEntry, OutputMessage, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::workbench::{git_that_reads_nothing, open_solution_in};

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
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    open_solution_in(&context, &workbench, folder.path()).expect("the solution opens");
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
        explanation: None,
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

/// Covers ERRORLIST-033 and OUTPUT-052: a place that a tool reported counts its column in UTF-16 units, and so do the places after an edit of the line.
#[test]
fn answer_request_when_a_line_with_letters_beyond_ascii_is_edited_should_still_lead_to_the_code() {
    // Each edit replaces a range of bytes of the text.
    let text = "first\nä漢🦀 Total\n";
    let reported = SourcePosition { line: 2, column: Some(6) };
    let cases = [
        ("a letter of two bytes before the code", (6, 6), "ö", (2, 7)),
        ("plain letters between the others and the code", (15, 15), "ab", (2, 8)),
        ("a letter of two units deleted", (11, 15), "", (2, 4)),
        ("the line split before the code", (15, 15), "\n", (3, 2)),
        ("the line joined to the one above", (5, 6), "", (1, 11)),
        ("letters behind the code", (21, 21), "漢漢", (2, 6)),
    ];

    for (case, (start, end), inserted, (line, column)) in cases {
        // Arrange
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Notes.txt");
        fs::write(&path, text).expect("the file can be written");
        let (output, source) = context
            .update(|app| Ok::<_, &'static str>((OutputService::register(app, "Example")?, ErrorListService::source(app, "Example")?)))
            .expect("nothing else has these names");
        let place = FilePlace { path: path.clone(), line: reported.line, column: reported.column };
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
            place: Some(EntryPlace { path: path.clone(), start: Some(reported), end: None }),
            tool: None,
            help_address: None,
            explanation: None,
        });
        source.publish();
        let run = |command: &'static str, pairs: &[(&str, &str)]| {
            let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
            let outcome = context.update(|app| CommandDispatcher::run(CommandId::new(command), &arguments, app));
            context.run_until_parked();
            context.executor().advance_clock(Duration::from_secs(1));
            context.run_until_parked();
            assert_eq!(outcome, CommandOutcome::Completed, "{case}: {command}");
        };
        let path_argument = path.to_string_lossy();
        run("file.open-file", &[("path", &path_argument)]);

        // Act
        run("editor.set-selection", &[("path", &path_argument), ("anchor", &start.to_string()), ("head", &end.to_string())]);
        run("editor.insert-text", &[("path", &path_argument), ("text", inserted)]);

        // Assert
        let entry = read_state(&context, "error-list.entries").pointer("/entries/0").cloned().unwrap_or_default();
        assert_eq!((entry.get("line"), entry.get("column")), (Some(&json!(line)), Some(&json!(column))), "{case}: {entry}");
        let id = entry.get("id").map_or_default(Value::to_string);
        for (command, argument, value) in [("output.go-to-message", "line", "0"), ("error-list.open-entry", "entry", &id)] {
            run("editor.set-selection", &[("path", &path_argument), ("anchor", "0"), ("head", "0")]);
            run(command, &[(argument, value)]);
            let document = read_state(&context, "shell.documents").pointer("/documents/0/state").cloned().unwrap_or_default();
            let caret = document.pointer("/selection/head").and_then(Value::as_u64).and_then(|offset| usize::try_from(offset).ok()).unwrap_or_default();
            let text_there = document.get("text").and_then(Value::as_str).and_then(|whole| whole.get(caret..)).unwrap_or_default();
            assert!(text_there.starts_with("Total"), "{case}: {command} leads to {text_there:?}");
        }
    }
}
