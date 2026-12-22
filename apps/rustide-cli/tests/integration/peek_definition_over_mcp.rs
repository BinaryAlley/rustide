//! Behavior test of AGENTS.md rule 62 for Peek Definition (specs/editor/peek-definition.md): an agent peeks at a definition, peeks again from inside the
//! view, reads what the view shows, moves between the two definitions and closes the view, through MCP alone, against a real workbench.

use std::{fs, path::Path, sync::Arc};

use gpui::TestAppContext;
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::{LanguageService, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use serde_json::{Value, json};

use crate::undo_redo_over_mcp::Agent;

/// The text of the document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of the file that holds the first definition: `Target` on line 2, and a use of `Deeper` at byte 28.
const TARGET: &str = "// first\nclass Target {\n    Deeper deeper;\n}\n";

/// The text of the file that holds the second definition.
const DEEPER: &str = "class Deeper;\n";

/// Registers a language service for C# files, whose answers the test chooses, and returns it.
pub(crate) fn serve_csharp(context: &TestAppContext) -> Arc<FakeLanguageService> {
    let service = Arc::new(FakeLanguageService::default());
    let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&service);
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: None,
                line_comment: None,
                classifier: None,
                language_service: Some(registered),
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });
    service
}

/// Returns the place of a name of six letters at `line` and column 7 of the file at `path`.
pub(crate) fn location(path: &Path, line: u32) -> SymbolLocation {
    SymbolLocation { path: path.to_path_buf(), start_line: line, start_column: 7, end_line: line, end_column: 13, code: Vec::new() }
}

/// Returns the peek view of the document at `path`, as `agent` reads it, or null.
pub(crate) fn peek_view(agent: &Agent, path: &str) -> Value {
    let documents = agent.read("state_shell_documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let document = all.iter().find(|document| document.get("path") == Some(&json!(path)));
    document.and_then(|document| document.pointer("/state/peekDefinition")).cloned().unwrap_or_default()
}

/// Covers PEEK-001, PEEK-002, PEEK-010, PEEK-012, PEEK-013 and PEEK-016 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_peeks_at_definitions_should_let_it_read_them_move_between_them_and_close_the_view() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    let [target, deeper] = [("Target.cs", TARGET), ("Deeper.cs", DEEPER)].map(|(name, text)| {
        let path = agent.folder.path().join(name);
        fs::write(&path, text).expect("the file can be written");
        path
    });
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 2)]);
    service.set_symbol_name("Target");
    let path = agent.open("Use.cs", USE).expect("the file can be written");

    // Act
    let selected = agent.call("command_editor_set-selection", &json!({ "anchor": "12" }));
    let peeked = agent.call("command_edit_peek-definition", &json!({}));
    let first = peek_view(&agent, &path);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1)]);
    let selected_inside = agent.call("command_editor_set-selection", &json!({ "anchor": "29" }));
    let peeked_again = agent.call("command_edit_peek-definition", &json!({}));
    let second = peek_view(&agent, &path);
    let went_back = agent.call("command_editor_peek-previous", &json!({}));
    let back = peek_view(&agent, &path);
    let closed = agent.call("command_editor_peek-close", &json!({}));
    let after = peek_view(&agent, &path);
    let closed_again = agent.call("command_editor_peek-close", &json!({}));

    // Assert
    let ran = [&selected, &peeked, &selected_inside, &peeked_again, &went_back, &closed];
    assert!(ran.iter().all(|(_, is_error)| !is_error), "every command of the agent ran: {ran:?}");
    assert_eq!((&first["line"], &first["current"], &first["hasKeyboard"]), (&json!(1), &json!(1), &json!(true)), "the view the agent reads: {first}");
    assert_eq!((&first["entries"][0]["file"], &first["entries"][0]["symbol"]), (&json!("Target.cs"), &json!("Target")));
    assert!(first["editor"]["visibleText"].as_str().is_some_and(|text| text.contains("class Target {")), "PEEK-016: the text in view: {first}");
    assert_eq!(second["entries"].as_array().map(Vec::len), Some(2), "PEEK-010: {second}");
    assert_eq!((&second["current"], &second["editor"]["path"]), (&json!(2), &json!(deeper.display().to_string())));
    assert_eq!((&back["current"], &back["editor"]["path"]), (&json!(1), &json!(target.display().to_string())));
    assert_eq!(after, Value::Null, "PEEK-012: the view is gone");
    assert!(closed_again.1, "closing a view that is not there is told as a failure: {closed_again:?}");
}

/// Covers PEEK-020, PEEK-022, PEEK-024 and PEEK-026 through MCP (AGENTS.md rules 61 and 62): an agent splits the editor, peeks, reads the pane of the view,
/// goes to the other pane and removes the split.
#[test]
fn serve_mcp_when_an_agent_peeks_in_a_split_editor_should_let_it_read_the_pane_of_the_view_and_keep_the_view_without_the_split() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    let target = agent.folder.path().join("Target.cs");
    fs::write(&target, TARGET).expect("the file can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 2)]);
    service.set_symbol_name("Target");
    let path = agent.open("Use.cs", USE).expect("the file can be written");

    // Act
    let selected = agent.call("command_editor_set-selection", &json!({ "anchor": "12" }));
    let split = agent.call("command_window_split-editor", &json!({}));
    let peeked = agent.call("command_edit_peek-definition", &json!({}));
    let opened = peek_view(&agent, &path);
    let moved = agent.call("command_window_next-split-pane", &json!({}));
    let in_other_pane = peek_view(&agent, &path);
    let removed = agent.call("command_window_remove-split", &json!({}));
    let after = peek_view(&agent, &path);

    // Assert
    let ran = [&selected, &split, &peeked, &moved, &removed];
    assert!(ran.iter().all(|(_, is_error)| !is_error), "every command of the agent ran: {ran:?}");
    assert_eq!((opened.get("pane"), &opened["hasKeyboard"]), (Some(&json!("lower")), &json!(true)), "PEEK-020: the view is in the pane that asked: {opened}");
    assert_eq!((in_other_pane.get("pane"), &in_other_pane["hasKeyboard"]), (Some(&json!("lower")), &json!(false)), "PEEK-022: {in_other_pane}");
    assert_eq!((after.get("pane"), &after["hasKeyboard"]), (Some(&Value::Null), &json!(false)), "PEEK-024: the upper pane stayed, and the view: {after}");
    assert_eq!(after["entries"].as_array().map(Vec::len), Some(1), "{after}");
}
