//! The behavior test of AGENTS.md rule 62 for the Error List: an agent reads the entries and the window, hides a severity, selects several entries and opens
//! one, through MCP alone, against a real workbench.

use std::{fs, path::PathBuf};

use gpui::TestAppContext;
use rustide::{Workbench, main_window_bounds, open_main_window};
use rustide_automation::start_automation;
use rustide_user_interface::{
    ErrorListService,
    fixtures::{expect_other_threads, with_mcp_on},
};
use rustide_workspace::{EntryPlace, ErrorListEntry, HostLaunchOptions, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, tool_call, tool_result};

/// The description of the entry with an explanation.
const ODD: &str = "odd";

/// Returns the entry `description` of `severity`, at the line 2 of the file at `path`.
fn entry(severity: Severity, description: &str, path: PathBuf) -> ErrorListEntry {
    ErrorListEntry {
        severity,
        code: Some("CS0103".to_owned()),
        description: description.to_owned(),
        project: None,
        place: Some(EntryPlace { path, start: Some(SourcePosition { line: 2, column: Some(3) }), end: None }),
        tool: None,
        help_address: None,
        explanation: (description == ODD).then(|| "and more of it".to_owned()),
    }
}

/// Covers ERRORLIST-018, ERRORLIST-025, ERRORLIST-026, ERRORLIST-029, ERRORLIST-060 to ERRORLIST-063 and BUILDBASE-003 and MENUBAR-030. None of it needs a
/// permission but the help, which starts the browser.
#[test]
#[expect(clippy::too_many_lines, reason = "one agent looks at the list, arranges it, uses it and edits in it, in order")]
fn serve_mcp_when_an_agent_works_with_the_error_list_should_do_what_a_person_can() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a folder can be made");
    let file = folder.path().join("Orders.txt");
    fs::write(&file, "first line\nsecond line\n").expect("the file can be written");
    let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    expect_other_threads(&context);
    let workbench = context.update(|app| Workbench::create_with_git(app, host, git_that_reads_nothing())).expect("the workbench is created once");
    // The rows are those on the screen, so there has to be one (ERRORLIST-064).
    context.update(|app| {
        let bounds = main_window_bounds(app, false);
        open_main_window(app, &workbench, bounds);
    });
    let source = context.update(|app| ErrorListService::source(app, "Test")).expect("no feature has this source");
    source.begin_run(1);
    for (severity, description) in [(Severity::Error, "broken"), (Severity::Warning, "doubtful"), (Severity::Warning, ODD), (Severity::Message, "a hint")] {
        source.add(entry(severity, description, file.clone()));
    }
    source.publish();
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let start = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    ];
    let call = |calls: &[(&str, Value)]| {
        let calls = (2..).zip(calls).map(|(id, (name, arguments))| tool_call(id, name, arguments));
        let messages: Vec<Value> = start.iter().cloned().chain(calls).collect();
        let responses = mcp_session(&context, &client, vec![folder.path().to_path_buf()], &messages);
        context.run_until_parked();
        responses.iter().skip(1).map(|response| tool_result(Some(response))).collect::<Vec<(Value, bool)>>()
    };

    // Act
    let shown = call(&[("command_view_error-list", json!({})), ("state_error-list_entries", json!({})), ("state_error-list_window", json!({}))]);
    let id = |position: usize| shown.get(1).map_or_else(String::new, |(list, _)| list["entries"][position]["id"].to_string());
    let odd = shown.get(1).and_then(|(list, _)| list["entries"].as_array()?.iter().find(|entry| entry["description"] == ODD)).cloned().unwrap_or_default();
    let arranged = call(&[
        ("command_error-list_toggle-column", json!({ "column": "source" })),
        ("command_error-list_toggle-details", json!({ "entry": odd["id"].to_string() })),
        ("command_error-list_show-project-rank", json!({})),
        ("state_error-list_window", json!({})),
    ]);
    let used = call(&[
        ("command_error-list_toggle-warnings", json!({})),
        ("command_error-list_select-entry", json!({ "entry": id(0) })),
        ("command_error-list_select-entry", json!({ "entry": id(3), "selection": "toggle" })),
        ("state_error-list_entries", json!({})),
        ("state_error-list_window", json!({})),
        ("command_error-list_open-entry", json!({ "entry": id(0) })),
        ("command_error-list_show-help", json!({})),
        ("state_shell_documents", json!({})),
    ]);

    let edited = call(&[
        ("command_view_error-list", json!({})),
        ("command_edit_copy", json!({})),
        ("command_edit_select-all", json!({})),
        ("state_error-list_entries", json!({})),
    ]);

    // Assert
    let errors = |results: &[(Value, bool)]| results.iter().map(|(_, is_error)| *is_error).collect::<Vec<bool>>();
    assert_eq!((errors(&shown), errors(&used)), (vec![false; 3], vec![false, false, false, false, false, false, true, false]), "{shown:?}\n{used:?}");
    assert_eq!(errors(&arranged), [false, false, true, false], "{arranged:?}");
    let rows = arranged[3].0["rows"].as_array().cloned().unwrap_or_default();
    assert!(rows.iter().any(|row| row["source"] == "Test") && rows.iter().any(|row| row["details"] == "and more of it"), "{rows:?}");
    let button =
        |window: &Value| window["toolbar"].as_array().into_iter().flatten().find(|control| control["command"] == "error-list.toggle-warnings").cloned();
    let texts = [&shown[2].0, &used[4].0].map(|window| button(window).map(|control| control["text"].clone()));
    assert_eq!(texts, [Some(json!("2 Warnings")), Some(json!("0 of 2 Warnings"))]);
    let entries: Vec<[Value; 2]> =
        used[3].0["entries"].as_array().into_iter().flatten().map(|entry| [entry["description"].clone(), entry["isSelected"].clone()]).collect();
    assert_eq!(entries, [[json!("broken"), json!(true)], [json!("a hint"), json!(true)]]);
    assert!(used[6].0["message"].as_str().is_some_and(|message| message.contains("Run Programs")), "the help: {}", used[6].0);
    assert_eq!(used[7].0["active"], json!(file.display().to_string()));
    assert_eq!(errors(&edited), [false, true, false, false], "{edited:?}");
    let selection: Vec<bool> = edited[3].0["entries"].as_array().into_iter().flatten().map(|entry| entry["isSelected"] == json!(true)).collect();
    assert_eq!(selection, [true, true], "Edit > Select All did not select the entries shown: {}", edited[3].0);
}
