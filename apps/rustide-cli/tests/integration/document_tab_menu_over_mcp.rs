//! The behavior test of AGENTS.md rule 62 for the context menu of a document tab: an agent reads the menu, closes tabs and restores one, through MCP alone,
//! against a real workbench.

use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{find_in_files_over_mcp::SharedWorkbench, workbench_over_mcp::entry_of};

/// The tool that reads the open documents.
const DOCUMENTS: &str = "state_shell_documents";

/// Returns the state of the open documents, as the agent reads it.
fn documents(shared: &SharedWorkbench) -> Value {
    shared.agent_call(DOCUMENTS, json!({})).0
}

/// Returns the titles of the open documents in `state`, in tab order.
fn titles(state: &Value) -> Vec<String> {
    let documents = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    documents.iter().filter_map(|document| document.get("title")?.as_str().map(str::to_owned)).collect()
}

/// Covers DOCWELL-057 and DOCWELL-059 to DOCWELL-063: what the menu offers works for an agent without a permission, but for starting the file manager.
#[test]
fn serve_mcp_when_an_agent_uses_the_menu_of_a_tab_should_close_and_restore_tabs() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let paths = ["Cart", "Shelf"].map(|name| files.write(&format!("Shop/App/{name}.cs"), &format!("class {name}\n{{\n}}\n")).display().to_string());
    files.add_project("App", &["Shop/App/Cart.cs", "Shop/App/Shelf.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    for path in &paths {
        shared.agent_call("command_file_open-file", json!({ "path": path }));
    }
    let menu = documents(&shared).get("tabMenu").cloned().unwrap_or_default();

    // Act
    let (_, others_failed) = shared.agent_call("command_window_close-other-tabs", json!({ "path": paths[0] }));
    let after_others = documents(&shared);
    let (_, restore_failed) = shared.agent_call("command_window_restore-closed-tab", json!({}));
    let after_restoring = documents(&shared);
    let (_, rows_failed) = shared.agent_call("command_window_show-tabs-in-multiple-rows", json!({}));
    let layout = documents(&shared).get("tabLayout").cloned();
    let (folder, folder_failed) = shared.agent_call("command_window_open-containing-folder", json!({}));
    let (_, all_failed) = shared.agent_call("command_window_close-all-tabs", json!({}));

    // Assert
    assert_eq!([others_failed, restore_failed, rows_failed, all_failed], [false; 4]);
    assert_eq!(entry_of(&menu, "file.save").get("label"), Some(&json!("Save Shelf.cs")), "{menu}");
    assert_eq!(entry_of(&menu, "window.close-other-tabs").get("isEnabled"), Some(&json!(true)), "{menu}");
    assert_eq!(titles(&after_others), ["Cart.cs"], "{after_others}");
    assert_eq!(titles(&after_restoring), ["Shelf.cs", "Cart.cs"], "{after_restoring}");
    assert_eq!(layout, Some(json!("multiple-rows")));
    assert!(folder_failed, "starting a program needs a permission: {folder}");
    assert_eq!(titles(&documents(&shared)), Vec::<String>::new());
}
