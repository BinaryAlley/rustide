//! The behavior test of AGENTS.md rule 62 for groups of documents: an agent parts a group, moves a tab between the groups and reads them, through MCP alone.

use std::{fs, path::PathBuf};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_user_interface::fixtures::with_mcp_on;
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, tool_call, tool_result};

/// Covers DOCWELL-079, DOCWELL-082, DOCWELL-083 and DOCWELL-085.
#[test]
fn new_vertical_document_group_when_an_agent_runs_it_should_be_told_in_the_state() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let [first, second] = ["first.txt", "second.txt"].map(|name| {
        let file = folder.path().join(name);
        fs::write(&file, "text\n").expect("the file can be written");
        file.display().to_string()
    });
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let messages = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        tool_call(2, "command_file_open-file", &json!({ "path": first })),
        tool_call(3, "command_file_open-file", &json!({ "path": second })),
        tool_call(4, "command_window_new-vertical-document-group", &json!({ "path": first })),
        tool_call(5, "state_shell_documents", &json!({})),
        tool_call(6, "command_window_move-to-previous-document-group", &json!({ "path": second })),
        tool_call(7, "state_shell_documents", &json!({})),
    ];

    // Act
    let responses = mcp_session(&context, &client, vec![folder.path().to_path_buf()], &messages);

    // Assert
    let documents_of = |state: &Value| -> Vec<Value> {
        let groups = state.get("groups").and_then(Value::as_array).cloned().unwrap_or_default();
        groups.iter().map(|group| group.get("documents").cloned().unwrap_or_default()).collect()
    };
    let (parted, _) = tool_result(responses.get(4));
    assert_eq!(documents_of(&parted), [json!([first]), json!([second])], "{parted}");
    assert_eq!((parted.get("active"), parted.get("groupDirection")), (Some(&json!(first)), Some(&json!("side-by-side"))), "{parted}");
    let (joined, _) = tool_result(responses.get(6));
    assert_eq!(documents_of(&joined), [json!([second, first])], "{joined}");
}
