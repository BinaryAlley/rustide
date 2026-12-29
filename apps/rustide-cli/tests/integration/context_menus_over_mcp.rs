//! The behavior test of the Solution Explorer's context menus through MCP, against a real workbench (specs/solution-explorer/context-menus.md): an agent reads
//! the rows that a person sees (AGENTS.md rules 61 and 62).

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
    assert_eq!([is_implemented("copy-full-path"), is_implemented("paste")], [Some(json!(true)), Some(json!(false))]);
}
