//! The behavior test of AGENTS.md rule 62 for the split editor: an agent splits an editor, works in both panes and takes the split away again, through MCP
//! alone, against a real workbench.

use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::SharedWorkbench;

/// The tool that reads the open documents.
const DOCUMENTS: &str = "state_shell_documents";

/// Returns the state of the first open document, as the agent reads it; `Null` when no document is open.
fn document(shared: &SharedWorkbench) -> Value {
    shared.agent_call(DOCUMENTS, json!({})).0.pointer("/documents/0/state").cloned().unwrap_or_default()
}

/// Covers SPLIT-020 and SPLIT-021: an agent splits an editor without a permission, sees both panes, types in each and removes the split.
#[test]
fn serve_mcp_when_an_agent_splits_an_editor_should_let_it_work_in_both_panes() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", "class Cart\n{\n    int Total;\n}\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let path = path.display().to_string();
    let (_, open_failed) = shared.agent_call("command_file_open-file", json!({ "path": path }));
    let third_line = "class Cart\n{\n".len().to_string();
    let (_, caret_failed) = shared.agent_call("command_editor_set-selection", json!({ "anchor": third_line, "head": third_line }));
    let at_first = document(&shared);

    // Act
    let (_, split_failed) = shared.agent_call("command_window_split-editor", json!({ "path": path, "share": "0.25" }));
    let split = document(&shared);
    let (again, again_failed) = shared.agent_call("command_window_split-editor", json!({}));
    let (_, next_failed) = shared.agent_call("command_window_next-split-pane", json!({}));
    let (_, typing_failed) = shared.agent_call("command_editor_insert-text", json!({ "text": "// a cart\n" }));
    let in_upper = document(&shared);
    let (_, move_failed) = shared.agent_call("command_window_move-split", json!({ "share": "0.5" }));
    let moved = document(&shared);
    let (_, remove_failed) = shared.agent_call("command_window_remove-split", json!({ "keep": "lower" }));
    let after = document(&shared);

    // Assert
    let failed = [open_failed, caret_failed, split_failed, next_failed, typing_failed, move_failed, remove_failed];
    assert_eq!(failed, [false; 7], "{split}, {in_upper}, {after}");
    assert_eq!(at_first["split"], Value::Null, "{at_first}");
    assert_eq!((&split["split"]["upperShare"], &split["split"]["focusedPane"]), (&json!(0.25), &json!("lower")), "{split}");
    assert_eq!(split["split"]["panes"][0]["caret"], json!({ "line": 1, "character": 1 }), "{split}");
    assert!(again_failed, "an editor that is split cannot be split again: {again}");
    assert_eq!(in_upper["split"]["focusedPane"], json!("upper"), "{in_upper}");
    assert_eq!(in_upper["text"], json!("// a cart\nclass Cart\n{\n    int Total;\n}\n"), "what the agent typed went to the upper pane's caret");
    assert_eq!(split["split"]["panes"][1]["caret"], json!({ "line": 3, "character": 1 }), "{split}");
    assert_eq!(in_upper["split"]["panes"][1]["caret"], json!({ "line": 4, "character": 1 }), "the lower pane's caret moved along with the text");
    assert_eq!(moved["split"]["upperShare"], json!(0.5), "{moved}");
    assert_eq!(after["split"], Value::Null, "{after}");
    assert_eq!(after["caret"], json!({ "line": 4, "character": 1 }), "the lower pane stayed");
}
