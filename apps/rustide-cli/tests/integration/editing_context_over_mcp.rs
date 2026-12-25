//! Behavior tests of AGENTS.md rule 62 for the overwrite mode, for how much is selected and for the line spacing: an agent switches, types, selects and reads
//! what the bottom bar shows a human, through MCP alone.

use serde_json::{Value, json};

use crate::undo_redo_over_mcp::Agent;

/// Returns the fields of the state of the document at `path` that this is about: its text, whether it overwrites, how many characters are selected, how many
/// carets there are, and the line spacing.
fn shown(agent: &Agent, path: &str) -> [Value; 5] {
    let documents = agent.read("state_shell_documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let state = all.iter().find(|document| document.get("path") == Some(&json!(path))).and_then(|document| document.get("state")).cloned().unwrap_or_default();
    ["text", "isOverwriting", "selectedCharacterCount", "caretCount", "lineSpacing"].map(|name| state.get(name).cloned().unwrap_or_default())
}

/// Covers OVERWRITE-001, OVERWRITE-010, OVERWRITE-040, SELCOUNT-007 and LINESPACE-006.
#[test]
fn serve_mcp_when_an_agent_overwrites_and_selects_should_let_it_read_what_the_bottom_bar_shows() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created once");
    let path = agent.open("notes.txt", "abcdef\n").expect("the file can be written");
    let at_first = shown(&agent, &path);

    // Act
    let switched = agent.call("command_edit_toggle-overwrite-mode", &json!({ "path": path }));
    agent.call("command_editor_insert-text", &json!({ "text": "x" }));
    let overwritten = shown(&agent, &path);
    agent.call("command_edit_toggle-overwrite-mode", &json!({}));
    agent.call("command_editor_insert-text", &json!({ "text": "y" }));
    agent.call("command_editor_set-selection", &json!({ "anchor": "2", "head": "5" }));
    agent.call("command_edit_insert-caret", &json!({ "anchor": "6", "head": "6" }));
    let selected = shown(&agent, &path);

    // Assert
    assert!(!switched.1, "{switched:?}");
    assert_eq!(at_first, [json!("abcdef\n"), json!(false), json!(0), json!(1), json!(1.0)]);
    assert_eq!(overwritten, [json!("xbcdef\n"), json!(true), json!(0), json!(1), json!(1.0)]);
    assert_eq!(selected, [json!("xybcdef\n"), json!(false), json!(3), json!(2), json!(1.0)]);
}
