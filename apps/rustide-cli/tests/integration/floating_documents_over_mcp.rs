//! The behavior test of AGENTS.md rule 62 for floating documents: an agent lets a document float, reads where, types in it, is asked about its unsaved changes
//! and docks it again, through MCP alone.

use std::{fs, path::PathBuf};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_user_interface::fixtures::with_mcp_on;
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{
    dangerous_actions_over_mcp::asked_question,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, tool_call, tool_result},
};

/// Covers DOCWELL-070, DOCWELL-073 and DOCWELL-076.
#[test]
fn float_document_when_an_agent_runs_it_should_keep_the_text_and_ask_before_it_is_lost() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = folder.path().join("Notes.txt");
    fs::write(&file, "first line\n").expect("the file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let path = file.display().to_string();
    let call = |calls: &[Value]| {
        let messages: Vec<Value> = [&initialize, &initialized].into_iter().chain(calls).cloned().collect();
        let responses = mcp_session(&context, &client, vec![folder.path().to_path_buf()], &messages);
        context.run_until_parked();
        responses
    };

    // Act
    let floating = call(&[
        tool_call(2, "command_file_open-file", &json!({ "path": path })),
        tool_call(3, "command_window_float-document", &json!({ "path": path, "x": "120", "y": "80", "width": "640", "height": "480" })),
        tool_call(4, "command_editor_set-selection", &json!({ "anchor": "0" })),
        tool_call(5, "command_editor_insert-text", &json!({ "text": "changed " })),
        tool_call(6, "state_shell_documents", &json!({})),
    ]);
    let closing = call(&[tool_call(7, "command_window_close-document", &json!({ "path": path }))]);
    let question = asked_question(Some(&tool_result(closing.get(1)))).expect("the result of closing names the question");
    let docking = call(&[
        tool_call(8, "command_window_answer-question", &json!({ "question": question, "answer": "cancel" })),
        tool_call(9, "command_window_dock-document", &json!({ "path": path })),
        tool_call(10, "state_shell_documents", &json!({})),
    ]);

    // Assert
    let field = |state: &Value, name: &str| state.pointer("/documents/0").and_then(|document| document.get(name)).cloned().unwrap_or_default();
    let (while_floating, _) = tool_result(floating.get(5));
    let place = json!({ "x": 120.0, "y": 80.0, "width": 640.0, "height": 480.0, "monitor": null });
    assert_eq!((field(&while_floating, "floating"), field(&while_floating, "isDirty")), (place, json!(true)), "{while_floating}");
    assert_eq!(while_floating.get("shownInWell"), Some(&Value::Null), "the well is empty: {while_floating}");
    let (docked, _) = tool_result(docking.get(3));
    assert_eq!((field(&docked, "floating"), field(&docked, "isDirty")), (Value::Null, json!(true)), "{docked}");
    assert_eq!(docked.get("shownInWell"), Some(&json!(path)), "{docked}");
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("first line\n"), "nothing was written");
}
