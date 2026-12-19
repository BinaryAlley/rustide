//! The behavior test of AGENTS.md rule 62 for docking beside the documents: an agent learns the targets and docks a tool window, through MCP alone, against a
//! real workbench.

use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::SharedWorkbench;

/// The tool that docks a tool window.
const DOCK_TOOL_WINDOW: &str = "command_window_dock-tool-window";

/// The tool that reads where the tool windows are.
const DOCKING: &str = "state_shell_docking";

/// Returns the value at the JSON pointer `pointer` in `value`, or `null`.
fn at(value: &Value, pointer: &str) -> Value {
    value.pointer(pointer).cloned().unwrap_or_default()
}

/// Returns the node of the documents in `node`, a node of the docked layout, with the windows of the pane that stands directly before it, if one does.
fn documents_in(node: &Value) -> Option<(Value, Option<Value>)> {
    let children = node.get("children")?.as_array()?;
    let position = children.iter().position(|child| at(child, "/node/kind") == "documentWell");
    position.map_or_else(
        || children.iter().find_map(|child| documents_in(&at(child, "/node"))),
        |index| {
            let before = index.checked_sub(1).and_then(|previous| children.get(previous)).map(|child| at(child, "/node/openWindows"));
            children.get(index).map(|child| (at(child, "/node"), before))
        },
    )
}

/// Covers DOCK-026 and DOCK-056: an agent docks a window beside the documents without a permission. What is not implemented is listed as such, and is refused
/// with a reason while everything stays where it is.
#[test]
fn serve_mcp_when_an_agent_docks_a_window_beside_the_documents_should_do_what_a_drop_does() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "class Cart;\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let dock = |target: &str| shared.agent_call(DOCK_TOOL_WINDOW, json!({ "toolWindow": "solution-explorer", "target": target }));
    let (at_first, _) = shared.agent_call(DOCKING, json!({}));

    // Act
    let refused = dock("documents:center");
    let (after_refusal, _) = shared.agent_call(DOCKING, json!({}));
    let docked = dock("documents:outside:left");
    let (after_docking, _) = shared.agent_call(DOCKING, json!({}));

    // Assert
    let targets = documents_in(&at(&at_first, "/layout/docked")).map_or_default(|(documents, _)| at(&documents, "/targets"));
    let is_listed =
        |name: &str, is_implemented: bool| targets.as_array().is_some_and(|all| all.contains(&json!({ "name": name, "isImplemented": is_implemented })));
    assert!(is_listed("documents:outside:left", true) && is_listed("documents:center", false), "{targets}");
    assert!(refused.1 && refused.0.to_string().contains("documents:center is not available in Rustide yet"), "{refused:?}");
    assert_eq!(at(&after_refusal, "/layout"), at(&at_first, "/layout"));
    assert!(!docked.1, "{docked:?}");
    let beside = documents_in(&at(&after_docking, "/layout/docked")).and_then(|(_, before)| before);
    assert_eq!(beside, Some(json!(["solution-explorer"])), "{after_docking}");
}
