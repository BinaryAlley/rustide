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

/// Returns the group with the open window `id` in `node`, a node of the docked layout.
fn group_with(node: &Value, id: &str) -> Option<Value> {
    if at(node, "/openWindows").as_array().is_some_and(|windows| windows.contains(&json!(id))) {
        return Some(node.clone());
    }
    node.get("children")?.as_array()?.iter().find_map(|child| group_with(&at(child, "/node"), id))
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
    assert!(refused.1 && refused.0.to_string().contains("Docking as a tab among the documents is not available in Rustide yet."), "{refused:?}");
    assert_eq!(at(&after_refusal, "/layout"), at(&at_first, "/layout"));
    assert!(!docked.1, "{docked:?}");
    let beside = documents_in(&at(&after_docking, "/layout/docked")).and_then(|(_, before)| before);
    assert_eq!(beside, Some(json!(["solution-explorer"])), "{after_docking}");
}

/// Covers DOCK-028 and DOCK-055: an agent docks a floating window with all its tabs at once, as a person does who drags it onto a guide.
#[test]
fn serve_mcp_when_an_agent_docks_a_whole_floating_group_should_dock_all_its_tabs() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "class Cart;\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let dock = |arguments: Value| shared.agent_call(DOCK_TOOL_WINDOW, arguments);
    let floated = shared.agent_call("command_window_float", json!({ "toolWindow": "solution-explorer" }));
    let (while_floating, _) = shared.agent_call(DOCKING, json!({}));
    let group_of_explorer = |state: &Value| {
        let floating = at(state, "/layout/floating").as_array().cloned().unwrap_or_default();
        floating.iter().find(|entry| at(entry, "/group/openWindows/0") == "solution-explorer").map(|entry| at(entry, "/group/id").to_string())
    };
    let group = group_of_explorer(&while_floating).expect("the Solution Explorer floats");
    let joined = dock(json!({ "toolWindow": "output", "target": format!("group:{group}:center") }));

    // Act
    let docked = dock(json!({ "toolWindow": "solution-explorer", "target": "documents:outside:left", "wholeGroup": "true" }));

    // Assert
    let (after, _) = shared.agent_call(DOCKING, json!({}));
    assert_eq!((floated.1, joined.1, docked.1), (false, false, false), "{floated:?}, {joined:?}, {docked:?}");
    let beside = documents_in(&at(&after, "/layout/docked")).and_then(|(_, before)| before);
    assert_eq!((beside, group_of_explorer(&after)), (Some(json!(["solution-explorer", "output"])), None), "{after}");
}

/// Covers DOCK-070: an agent sees where floating windows are, and is told why it cannot move one that is a window of the desktop. The desktop of the headless
/// workbench tells the places of windows.
#[test]
fn serve_mcp_when_an_agent_moves_a_floating_window_of_the_desktop_should_be_told_why_not() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "class Cart;\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let floated = shared.agent_call("command_window_float", json!({ "toolWindow": "solution-explorer" }));
    let (before, _) = shared.agent_call(DOCKING, json!({}));

    // Act
    let moved = shared.agent_call("command_window_place-floating-tool-window", json!({ "toolWindow": "solution-explorer", "x": "10" }));

    // Assert
    let (after, _) = shared.agent_call(DOCKING, json!({}));
    assert!(!floated.1 && moved.1 && moved.0.to_string().contains("window of the desktop"), "{floated:?}, {moved:?}");
    assert_eq!((at(&after, "/floatingIn"), at(&after, "/layout")), (json!("own-windows"), at(&before, "/layout")));
}

/// Covers DOCK-071: an agent sees for each floating group what it is in, and is told why there is nothing to do where floating windows are windows of the
/// desktop anyway, as they are on the desktop of the headless workbench.
#[test]
fn serve_mcp_when_an_agent_undocks_or_returns_a_window_of_the_desktop_should_be_told_why_not() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "class Cart;\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let floated = shared.agent_call("command_window_float", json!({ "toolWindow": "solution-explorer" }));
    let (before, _) = shared.agent_call(DOCKING, json!({}));

    for tool in ["command_window_undock-to-window", "command_window_return-to-main-window"] {
        // Act
        let (told, is_refused) = shared.agent_call(tool, json!({ "toolWindow": "solution-explorer" }));

        // Assert
        assert!(!floated.1 && is_refused && told.to_string().contains("windows of the desktop here"), "{tool}: {told}");
    }
    let (after, _) = shared.agent_call(DOCKING, json!({}));
    let floating = at(&after, "/layout/floating").as_array().cloned().unwrap_or_default();
    assert!(!floating.is_empty() && floating.iter().all(|entry| at(entry, "/shownIn") == "own-window"), "{after}");
    assert_eq!(at(&after, "/layout"), at(&before, "/layout"));
}

/// Covers DOCK-076: an agent puts a tool window at a place among the tabs of a group, as a person does who drops it on them, and reads that nothing is dragged.
#[test]
fn serve_mcp_when_an_agent_docks_a_window_at_a_place_among_tabs_should_put_its_tab_there() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "class Cart;\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let dock = |id: &str, target: &str| shared.agent_call(DOCK_TOOL_WINDOW, json!({ "toolWindow": id, "target": target }));
    let beside = dock("solution-explorer", "documents:outside:left");
    let (state, _) = shared.agent_call(DOCKING, json!({}));
    let group = group_with(&at(&state, "/layout/docked"), "solution-explorer").map(|found| at(&found, "/id")).expect("the Solution Explorer is docked");

    // Act
    let joined = dock("output", &format!("group:{group}:tab:0"));
    let refused = dock("output", &format!("group:{group}:tab:first"));

    // Assert
    let (after, _) = shared.agent_call(DOCKING, json!({}));
    assert_eq!((beside.1, joined.1, refused.1), (false, false, true), "{beside:?}, {joined:?}, {refused:?}");
    let tabs = group_with(&at(&after, "/layout/docked"), "output").map(|found| (at(&found, "/openWindows"), at(&found, "/shownWindow")));
    assert_eq!(tabs, Some((json!(["output", "solution-explorer"]), json!("output"))), "{after}");
    assert_eq!(after.get("drag"), Some(&Value::Null));
}

/// Covers DOCK-077: an agent gives a tool window another place in its own group, as a person does who drags its tab along the row.
#[test]
fn serve_mcp_when_an_agent_docks_a_window_at_another_place_in_its_own_group_should_reorder_the_tabs() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "class Cart;\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let dock = |id: &str, target: &str| shared.agent_call(DOCK_TOOL_WINDOW, json!({ "toolWindow": id, "target": target }));
    let beside = dock("solution-explorer", "documents:outside:left");
    let (state, _) = shared.agent_call(DOCKING, json!({}));
    let group = group_with(&at(&state, "/layout/docked"), "solution-explorer").map(|found| at(&found, "/id")).expect("the Solution Explorer is docked");
    let joined = dock("output", &format!("group:{group}:tab:0"));

    // Act
    let moved = dock("output", &format!("group:{group}:tab:1"));

    // Assert
    let (after, _) = shared.agent_call(DOCKING, json!({}));
    assert_eq!((beside.1, joined.1, moved.1), (false, false, false), "{beside:?}, {joined:?}, {moved:?}");
    let tabs = group_with(&at(&after, "/layout/docked"), "output").map(|found| (at(&found, "/id"), at(&found, "/openWindows"), at(&found, "/shownWindow")));
    assert_eq!(tabs, Some((group, json!(["solution-explorer", "output"]), json!("output"))), "{after}");
}
