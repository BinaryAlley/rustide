//! Behavior tests of AGENTS.md rules 61 to 63 for renaming a symbol (specs/editor/rename.md): an agent renames, reads what came of it, and takes it back,
//! through MCP alone.

use std::{fs, path::PathBuf};

use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, RenameChanges, RenameOverloads, RenamePlaces, RenamedSymbol, Utf16Place, fixtures::FakeLanguageService,
};
use rustide_text::ByteOffset;
use serde_json::{Value, json};

use crate::{peek_definition_over_mcp::serve_csharp, undo_redo_over_mcp::Agent};

/// The text of the file whose class is renamed.
const CART: &str = "class Cart\n{\n    Cart other;\n}\n";

/// The text of a file that is not open and uses the class.
const SHELF: &str = "class Shelf { Cart cart; }\n";

/// The SHA-256 of [`SHELF`].
const HASH_OF_SHELF: &str = "47cc0840df8067d4a01f5e8cbab413d2b2aa3958621e8b75658b77d75a6acb3b";

/// The tool that renames.
const RENAME: &str = "command_edit_rename";

/// Returns the text of the open document at `path`, as the agent reads it.
fn text_of(agent: &Agent, path: &str) -> Value {
    let documents = agent.read("state_shell_documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter().find(|document| document.get("path") == Some(&json!(path))).and_then(|document| document.pointer("/state/text")).cloned().unwrap_or_default()
}

/// Returns a change of the file at `path` that puts `Hamper` in the place of the four code units at each of `starts`.
fn change(path: PathBuf, text: ChangedText, starts: &[u32]) -> ChangedFile {
    let edit = |start: &u32| ChangedPlace { range: Utf16Place::new(*start)..Utf16Place::new(*start + 4), text: "Hamper".to_owned() };
    ChangedFile { path, text, edits: starts.iter().map(edit).collect() }
}

/// Runs the tool that renames the class in the document at `path` to `Hamper`, answers it with the changes of that document and of `others`, and returns the
/// entry of its operation.
fn rename(agent: &Agent, service: &FakeLanguageService, path: &str, others: Vec<ChangedFile>) -> Value {
    let (started, _) = agent.call(RENAME, &json!({ "path": path, "newName": "Hamper" }));
    let symbol = RenamedSymbol {
        name: "Cart".to_owned(),
        range: ByteOffset::new(6)..ByteOffset::new(10),
        overloads: RenameOverloads::None,
        type_file: None,
        files: Vec::new(),
    };
    let call = service.rename_places_calls().len().saturating_sub(1);
    service.answer_rename_places_with(call, Ok(RenamePlaces::Found(symbol)));
    agent.context.run_until_parked();
    let Some((snapshot, ..)) = service.rename_calls().pop() else { return started };
    let mut files = vec![change(PathBuf::from(path), ChangedText::Open(snapshot.version()), &[6, 17])];
    files.extend(others);
    service.answer_rename_with(service.rename_calls().len() - 1, Ok(RenameChanges::Renamed { files, conflicts: Vec::new(), has_more_conflicts: false }));
    agent.context.run_until_parked();
    let state = agent.read("state_editor_agent-commands");
    let operations = state.get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
    operations.into_iter().find(|entry| entry.get("operation") == started.get("operation")).unwrap_or(started)
}

/// Covers RENAME-019, RENAME-022, RENAME-023 and RENAME-034: open documents need no permission, a closed file needs Change Closed Files, and one Undo takes
/// the rename back.
#[test]
fn serve_mcp_when_an_agent_renames_should_tell_the_end_and_let_it_undo() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    service.offer_rename();
    let shelf = agent.folder.path().join("Shelf.cs");
    fs::write(&shelf, SHELF).expect("the file can be written");
    let path = agent.open("Cart.cs", CART).expect("the file can be written");
    agent.call("command_editor_set-selection", &json!({ "anchor": "8", "head": "8" }));

    // Act
    let refused = rename(&agent, &service, &path, vec![change(shelf.clone(), ChangedText::Closed(HASH_OF_SHELF.to_owned()), &[14])]);
    let after_refusal = (text_of(&agent, &path), fs::read_to_string(&shelf).ok());
    let finished = rename(&agent, &service, &path, Vec::new());
    let renamed = text_of(&agent, &path);
    let undone = agent.call("command_edit_undo", &json!({}));

    // Assert
    let message = refused.get("message").and_then(Value::as_str).unwrap_or_default();
    assert!(refused.get("status") == Some(&json!("failed")) && message.contains("Change Closed Files"), "{refused}");
    assert_eq!(after_refusal, (json!(CART), Some(SHELF.to_owned())));
    assert_eq!(finished.get("status"), Some(&json!("finished")), "{finished}");
    assert_eq!(renamed, json!(CART.replace("Cart", "Hamper")));
    assert!(!undone.1, "{undone:?}");
    assert_eq!(text_of(&agent, &path), json!(CART));
}

/// Covers RENAME-013 and RENAME-023: without a name an agent gets the box, which it reads as state, and what is no name is refused at once.
#[test]
fn serve_mcp_when_an_agent_gives_no_name_should_open_the_box() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    service.offer_rename();
    agent.open("Cart.cs", CART).expect("the file can be written");

    // Act
    let (empty, is_empty_error) = agent.call(RENAME, &json!({ "newName": " " }));
    let calls_for_empty = service.rename_places_calls().len();
    let (without, is_without_error) = agent.call(RENAME, &json!({}));
    let (state, is_state_error) = agent.call("state_editor_rename", &json!({}));

    // Assert
    assert!(is_empty_error && empty.to_string().contains("The new name is not a valid name."), "{empty}");
    assert_eq!((calls_for_empty, service.rename_places_calls().len()), (0, 1));
    assert!(!is_without_error, "{without}");
    assert!(!is_state_error && state.to_string().contains("oldName"), "{state}");
}

/// Covers RENAME-023, RENAME-034 and RENAME-035 for hostile input: a name that is no text, or none at all, is refused, and the open box, its places and the
/// text stay as they are.
#[test]
fn serve_mcp_when_the_name_for_the_box_is_no_text_should_refuse_it_and_leave_the_box() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    service.offer_rename();
    let path = agent.open("Cart.cs", CART).expect("the file can be written");
    agent.call("command_editor_set-selection", &json!({ "anchor": "8", "head": "8" }));
    agent.call(RENAME, &json!({}));
    let before = agent.read("state_editor_rename");

    for arguments in [json!({}), json!({ "name": 5 }), json!({ "name": null }), json!({ "name": true }), json!({ "name": ["Hamper"] }), json!({ "name": {} })] {
        // Act
        let (told, is_error) = agent.call("command_edit_set-new-name", &arguments);

        // Assert
        assert!(is_error, "{arguments}: {told}");
        assert_eq!(agent.read("state_editor_rename"), before, "{arguments}");
    }
    assert_eq!((before.get("newName"), text_of(&agent, &path)), (Some(&json!("Cart")), json!(CART)));
}
