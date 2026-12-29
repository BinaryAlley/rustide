//! Behavior test of AGENTS.md rule 62 for the box about the parameters of a call (specs/editor/parameter-info.md): an agent types a call, reads what it
//! expects, changes the overload and closes the box, through MCP alone, against a real workbench with the C# support of Rustide and a stand-in for its
//! language service.

use rustide_language::{CallInformation, CallOverload, CallParameter, DescriptionPart};
use rustide_text::ByteOffset;
use serde_json::{Value, json};

use crate::{peek_definition_over_mcp::serve_csharp, undo_redo_over_mcp::Agent};

/// Returns the overload `Add` with parameters of the names `names`.
fn overload(names: &[&str]) -> CallOverload {
    let part = |text: String| vec![DescriptionPart { text, classification: None }];
    let parameter =
        |name: &&str| CallParameter { name: (*name).to_owned(), parts: part(format!("string {name}")), takes_rest: false, documentation: Vec::new() };
    CallOverload {
        before_parameters: part("void Add(".to_owned()),
        parameters: names.iter().map(parameter).collect(),
        after_parameters: part(")".to_owned()),
        documentation: part("Adds something.".to_owned()),
    }
}

/// Returns the box of the document at `path`, as `agent` reads it, or null.
fn parameter_info(agent: &Agent, path: &str) -> Value {
    let documents = agent.read("state_shell_documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let document = all.iter().find(|document| document.get("path") == Some(&json!(path)));
    document.and_then(|document| document.pointer("/state/parameterInfo")).cloned().unwrap_or_default()
}

/// Covers PARAMINFO-001, PARAMINFO-002, PARAMINFO-007, PARAMINFO-008, PARAMINFO-009 and PARAMINFO-013 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_types_a_call_should_let_it_read_the_parameters_and_change_the_overload() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    let overloads = vec![overload(&["name"]), overload(&["name", "count"])];
    service.describe_call(CallInformation { start: ByteOffset::new(0), open: ByteOffset::new(3), is_attribute: false, called: None, overloads }, ')');
    let path = agent.open("Use.cs", "Add").expect("the file can be written");
    let type_text = |text: &str| agent.call("command_editor_insert-text", &json!({ "text": text }));

    // Act
    let placed = agent.call("command_editor_set-selection", &json!({ "anchor": "3" }));
    let typed = type_text("(");
    let opened = parameter_info(&agent, &path);
    let next = agent.call("command_parameter-info_next-overload", &json!({}));
    let chosen = parameter_info(&agent, &path);
    let argument = [type_text("\"a, b\""), type_text(",")];
    let second = parameter_info(&agent, &path);
    let closed = agent.call("command_parameter-info_close", &json!({}));
    let after = parameter_info(&agent, &path);
    let closed_again = agent.call("command_parameter-info_close", &json!({}));
    let reopened = agent.call("command_edit_parameter-info", &json!({}));
    let shown_again = parameter_info(&agent, &path);

    // Assert
    let ran = [&placed, &typed, &next, &argument[0], &argument[1], &closed, &reopened];
    assert!(ran.iter().all(|(_, is_error)| !is_error), "every command of the agent ran: {ran:?}");
    assert_eq!((&opened["shownOverload"], &opened["currentParameter"]), (&json!(0), &json!(0)), "{opened}");
    assert_eq!(opened["overloads"][1]["signature"], json!("void Add(string name, string count)"), "{opened}");
    assert_eq!(chosen["shownOverload"], json!(1), "PARAMINFO-008: {chosen}");
    assert_eq!(second["currentParameter"], json!(1), "PARAMINFO-007: a comma in a text is no end of an argument: {second}");
    assert_eq!(after, Value::Null, "PARAMINFO-003: the box is gone");
    assert!(closed_again.1, "closing a box that is not there is told as a failure: {closed_again:?}");
    assert_eq!((&shown_again["shownOverload"], &shown_again["currentParameter"]), (&json!(1), &json!(1)), "PARAMINFO-002: {shown_again}");
}
