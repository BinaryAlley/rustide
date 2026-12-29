//! Behavior tests of AGENTS.md rule 62 for the coding conventions of a project (specs/editor/coding-conventions.md): an agent opens, indents, saves and reads
//! what counts for a document, through MCP alone.

use std::{fs, path::Path};

use serde_json::{Value, json};

use crate::undo_redo_over_mcp::Agent;

/// Returns the fields of the state of the document at `path` that this is about: its text, the conventions, and what typing writes.
fn shown(agent: &Agent, path: &str) -> [Value; 5] {
    let documents = agent.read("state_shell_documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let state = all.iter().find(|document| document.get("path") == Some(&json!(path))).and_then(|document| document.get("state")).cloned().unwrap_or_default();
    ["text", "codingConventions", "indentation", "indentSize", "lineEnding"].map(|name| state.get(name).cloned().unwrap_or_default())
}

/// Covers CONVENTION-030 to CONVENTION-032, CONVENTION-040, CONVENTION-041, CONVENTION-080 and CONVENTION-081.
#[test]
fn serve_mcp_when_a_project_has_conventions_should_let_an_agent_follow_and_read_them() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created once");
    let conventions = agent
        .open(
            ".editorconfig",
            "root = true\n[*.txt]\nindent_style = space\nindent_size = 3\nend_of_line = lf\ntrim_trailing_whitespace = true\n\
             insert_final_newline = true\nsecret_pair = hunter2\n",
        )
        .expect("the file can be written");
    let path = agent.open("notes.txt", "a  \nb").expect("the file can be written");
    let at_first = shown(&agent, &path);

    // Act
    let indented = agent.call("command_editor_indent", &json!({}));
    let saved = agent.call("command_file_save", &json!({}));

    // Assert
    assert!(!indented.1 && !saved.1, "{indented:?} {saved:?}");
    let known = json!({ "indentStyle": "space", "indentSize": 3, "endOfLine": "lf", "trimTrailingWhitespace": true, "insertFinalNewline": true });
    assert_eq!(at_first, [json!("a  \nb"), known.clone(), json!("SPC"), json!(3), json!("LF")]);
    assert_eq!(shown(&agent, &path), [json!("   a\nb\n"), known, json!("SPC"), json!(3), json!("LF")]);
    assert_eq!(fs::read_to_string(Path::new(&path)).ok().as_deref(), Some("   a\nb\n"));
    assert!(Path::new(&conventions).is_file(), "the convention file is gone");
}
