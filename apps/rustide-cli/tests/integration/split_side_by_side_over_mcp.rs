//! The behavior test of AGENTS.md rule 62 for the editor that is split side by side: an agent splits, works in both panes and takes the split away again,
//! through MCP alone, against a real workbench.

use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::SharedWorkbench;

/// Covers SPLIT-035 and SPLIT-036: an agent splits an editor side by side without a permission, sees both panes, types in the right one and keeps it.
#[test]
fn serve_mcp_when_an_agent_splits_an_editor_side_by_side_should_let_it_work_in_both_panes() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", "class Cart\n{\n}\n").display().to_string();
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let document = || shared.agent_call("state_shell_documents", json!({})).0.pointer("/documents/0/state").cloned().unwrap_or_default();
    let failed = |tool: &str, arguments: Value| shared.agent_call(tool, arguments).1;
    let open_failed = failed("command_file_open-file", json!({ "path": path }));
    let caret_failed = failed("command_editor_set-selection", json!({ "anchor": "11", "head": "11" }));

    // Act
    let split_failed = failed("command_window_split-editor", json!({ "path": path, "direction": "side-by-side", "share": "0.25" }));
    let split = document();
    let again_failed = failed("command_window_split-editor", json!({}));
    let next_failed = failed("command_window_next-split-pane", json!({}));
    let typing_failed = failed("command_editor_insert-text", json!({ "text": "// a cart\n" }));
    let in_right = document();
    let wrong_pane_failed = failed("command_window_remove-split", json!({ "keep": "upper" }));
    let remove_failed = failed("command_window_remove-split", json!({ "keep": "right" }));
    let after = document();

    // Assert
    assert_eq!([open_failed, caret_failed, split_failed, next_failed, typing_failed, remove_failed], [false; 6], "{split}, {in_right}, {after}");
    assert_eq!([again_failed, wrong_pane_failed], [true; 2]);
    let told = (&split["split"]["direction"], &split["split"]["leftShare"], &split["split"]["focusedPane"]);
    assert_eq!(told, (&json!("side-by-side"), &json!(0.25), &json!("left")), "{split}");
    assert_eq!(in_right["split"]["focusedPane"], json!("right"), "{in_right}");
    assert_eq!(in_right["text"], json!("// a cart\nclass Cart\n{\n}\n"), "what the agent typed went to the right pane's caret");
    assert_eq!(in_right["split"]["panes"][0]["caret"], json!({ "line": 3, "character": 1 }), "the left pane's caret moved along with the text");
    assert_eq!((&after["split"], &after["caret"]), (&Value::Null, &json!({ "line": 2, "character": 1 })), "the right pane stayed");
}
