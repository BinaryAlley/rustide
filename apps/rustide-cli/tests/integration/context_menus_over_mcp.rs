//! The behavior test of the Solution Explorer's context menus through MCP, against a real workbench (specs/solution-explorer/context-menus.md): an agent reads
//! the rows that a person sees (AGENTS.md rules 61 and 62).

use rustide_user_interface::{OPEN_SOLUTIONS, fixtures::switch_agent_permissions_on};
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::{Value, json};

use crate::new_files_over_mcp::{FilesSession, node};

/// The rows of the menu of a project of the older format in a solution without tests, by the end of their command or their label (SECTX-030).
const OLDER_FORMAT: [&str; 34] = [
    "build",
    "rebuild",
    "clean",
    "Analyze and Code Cleanup",
    "---",
    "collapse-all-descendants",
    "scope-to-this",
    "new-view",
    "---",
    "Build Dependencies",
    "---",
    "Add",
    "manage-packages",
    "---",
    "configure-startup-projects",
    "set-as-startup-project",
    "Debug",
    "---",
    "Git",
    "---",
    "cut",
    "paste",
    "remove",
    "rename-in-solution",
    "---",
    "unload-project",
    "load-direct-dependencies",
    "load-entire-dependency-tree",
    "---",
    "copy-full-path",
    "open-folder-in-file-explorer",
    "open-in-terminal",
    "---",
    "properties",
];

/// Covers FILEOP-210 and SECTX-042 through MCP: an agent selects several projects and reads which rows are selected and the menu that they have in common.
#[test]
fn serve_mcp_when_an_agent_selects_several_projects_should_read_the_menu_of_both() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    session.call("command_solution-explorer_select-node", &json!({ "node": node(&files, "Sample.Listing", "") }));
    let before = session.state("state_solution-explorer_tree");
    let is_project = |row: &&Value| row.get("kind").and_then(Value::as_str).is_some_and(|kind| kind.starts_with("Project("));
    let rows = before.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let keys: Vec<&str> = rows.iter().filter(is_project).filter_map(|row| row.get("key").and_then(Value::as_str)).take(2).collect();

    // Act
    let selected = session.call("command_solution-explorer_select-nodes", &json!({ "nodes": keys.join(";") }));
    let state = session.state("state_solution-explorer_tree");

    // Assert
    assert_eq!(keys.len(), 2, "the sample has two projects");
    assert!(!selected.1, "{selected:?}");
    let shown = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let chosen = shown.iter().filter(|row| row.get("isSelected") == Some(&json!(true)));
    assert_eq!(chosen.filter_map(|row| row.get("key").and_then(Value::as_str)).collect::<Vec<_>>(), keys);
    let first_label = state.pointer("/contextMenu/0/label").and_then(Value::as_str);
    assert_eq!(first_label, Some("Build Selection"));
}

/// Covers SECTX-056 and SECTX-060 through MCP: an agent unloads a project only once a person has turned Open Solutions on, and reads that it is unloaded.
#[test]
fn serve_mcp_when_an_agent_unloads_a_project_should_need_open_solutions() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    let unloading = json!({ "node": node(&files, "Sample.Library", "") });
    let is_unloaded = || {
        let rows = session.state("state_solution-explorer_tree").get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter().any(|row| row.get("text") == Some(&json!("Sample.Library (unloaded)")))
    };

    // Act
    let refused = session.call("command_solution-explorer_unload-project", &unloading);
    let after_refusal = is_unloaded();
    session.context.update(|app| switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]));
    let allowed = session.call("command_solution-explorer_unload-project", &unloading);

    // Assert
    assert!(refused.1 && refused.0.contains("Open Solutions"), "{refused:?}");
    assert!(!after_refusal, "nothing was unloaded without the permission");
    assert!(!allowed.1, "{allowed:?}");
    assert!(is_unloaded(), "the state shows the unloaded project");
}

/// Covers SECTX-025 and SECTX-030 through MCP: the state has the rows of the drawn menu and none that is left out, and says which do nothing yet.
#[test]
fn serve_mcp_when_an_agent_selects_a_project_should_read_the_rows_of_its_context_menu() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");

    // Act
    let selected = session.call("command_solution-explorer_select-node", &json!({ "node": node(&files, "Sample.Listing", "") }));
    let state = session.state("state_solution-explorer_tree");

    // Assert
    assert!(!selected.1, "{selected:?}");
    let rows = state.get("contextMenu").and_then(Value::as_array).cloned().unwrap_or_default();
    let name_of = |row: &Value| {
        let text = |field: &str| row.get(field).and_then(Value::as_str).map(|text| text.trim_start_matches("solution-explorer.").to_owned());
        text("command").or_else(|| text("label")).unwrap_or_else(|| "---".to_owned())
    };
    let names: Vec<String> = rows.iter().map(name_of).collect();
    assert_eq!(names, OLDER_FORMAT);
    let is_implemented = |name: &str| rows.iter().find(|row| name_of(row) == name).and_then(|row| row.get("isImplemented").cloned());
    assert_eq!([is_implemented("copy-full-path"), is_implemented("paste")], [Some(json!(true)), Some(json!(true))]);
}
