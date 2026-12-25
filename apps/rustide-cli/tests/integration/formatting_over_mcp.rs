//! Behavior tests of AGENTS.md rules 61 to 63 for formatting code (specs/editor/formatting.md): an agent formats a file and what it has selected, reads what
//! came of it, and takes it back, through MCP alone.

use std::fs;

use rustide_language::{FormattingScope, FormattingTrigger};
use rustide_text::ByteOffset;
use serde_json::{Value, json};

use crate::{peek_definition_over_mcp::serve_csharp, undo_redo_over_mcp::Agent};

/// A file with two statements that are not in style.
const USE: &str = "class Use\n{\n    int  first=1;\n    int  second=2;\n}\n";

/// The tool that formats a document.
const FORMAT_DOCUMENT: &str = "command_edit_format-document";

/// The tool that formats what is selected.
const FORMAT_SELECTION: &str = "command_edit_format-selection";

/// The tool that reads what came of it.
const FORMATTING: &str = "state_editor_formatting";

/// Returns the text of the open document at `path`, as the agent reads it.
fn text_of(agent: &Agent, path: &str) -> Value {
    let documents = agent.read("state_shell_documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter().find(|document| document.get("path") == Some(&json!(path))).and_then(|document| document.pointer("/state/text")).cloned().unwrap_or_default()
}

/// Covers FORMAT-001, FORMAT-003, FORMAT-016 and FORMAT-017: an agent needs no permission, reads how many lines changed, and one Undo takes all of it back.
#[test]
fn serve_mcp_when_an_agent_formats_a_document_should_tell_the_changed_lines_and_let_it_undo() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    service.format_after(Vec::new());
    service.replace_when_formatting("int  ", "int ");
    let path = agent.open("Use.cs", USE).expect("the file can be written");

    // Act
    let (answer, is_error) = agent.call(FORMAT_DOCUMENT, &json!({ "path": path }));
    let formatted = text_of(&agent, &path);
    let state = agent.read(FORMATTING);
    let undone = agent.call("command_edit_undo", &json!({}));

    // Assert
    assert!(!is_error && !undone.1, "{answer} {undone:?}");
    assert_eq!(formatted, json!(USE.replace("int  ", "int ")));
    let expected = json!([{ "operation": answer.get("operation"), "status": "finished", "changedLineCount": 2, "message": null }]);
    assert!(answer.get("operation").is_some_and(Value::is_u64), "{answer}");
    assert_eq!(state.get("operations"), Some(&expected));
    assert_eq!(text_of(&agent, &path), json!(USE));
}

/// Covers FORMAT-004: an agent formats what it has selected.
#[test]
fn serve_mcp_when_an_agent_formats_a_selection_should_ask_for_that_part() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    service.format_after(Vec::new());
    agent.open("Use.cs", USE).expect("the file can be written");
    agent.call("command_editor_set-selection", &json!({ "anchor": "12", "head": "29" }));

    // Act
    let (answer, is_error) = agent.call(FORMAT_SELECTION, &json!({}));

    // Assert
    assert!(!is_error, "{answer}");
    let scopes: Vec<FormattingScope> = service.format_calls().into_iter().map(|(_, scope, _)| scope).collect();
    assert_eq!(scopes, [FormattingScope::Range(ByteOffset::new(12)..ByteOffset::new(29))]);
}

/// Covers FORMAT-017: what an agent types formats like what a person types when it is a single character, and stays as it was given when it is longer.
#[test]
fn serve_mcp_when_an_agent_types_should_format_after_a_single_character_only() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    service.format_after(vec![FormattingTrigger::Typed(';')]);
    service.replace_when_formatting("=", " = ");
    let path = agent.open("Use.cs", "").expect("the file can be written");

    // Act
    agent.call("command_editor_insert-text", &json!({ "text": "a=1;" }));
    let after_text = text_of(&agent, &path);
    agent.call("command_editor_insert-text", &json!({ "text": ";" }));

    // Assert
    assert_eq!((after_text, text_of(&agent, &path)), (json!("a=1;"), json!("a = 1;;")));
}

/// Covers FORMAT-001 and AGENTS.md rule 63: a file outside the folders of the agent is not formatted, and its language is not asked.
#[test]
fn serve_mcp_when_the_file_is_outside_the_folders_of_the_agent_should_refuse() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    service.format_after(Vec::new());
    agent.open("Use.cs", USE).expect("the file can be written");
    let outside = tempfile::tempdir().expect("a temporary folder can be made");
    let vault = outside.path().join("Vault.cs");
    fs::write(&vault, USE).expect("the file can be written");

    // Act
    let (answer, is_error) = agent.call(FORMAT_DOCUMENT, &json!({ "path": vault.to_string_lossy() }));

    // Assert
    assert!(is_error, "{answer}");
    assert_eq!(service.format_calls().len(), 0);
}
