//! The behavior test of AGENTS.md rule 62 for the zoom that documents open at (EDITOR-139 to EDITOR-141): an agent reads the zoom that the user set last,
//! opens documents at it and does not change it, through MCP alone, against a real workbench.

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::SharedWorkbench;

/// Returns the zoom of each open document in the order of their tabs, in percent, as the agent reads it.
fn zooms(shared: &SharedWorkbench) -> Vec<Value> {
    let (documents, _) = shared.agent_call("state_shell_documents", json!({}));
    let of_document = |document: &Value| document.pointer("/state/zoomPercent").cloned().unwrap_or_default();
    documents.get("documents").and_then(Value::as_array).into_iter().flatten().map(of_document).collect()
}

/// Returns the zoom that the user set last and the page of the options window it is on, as the agent reads them among the settings.
fn last_zoom(shared: &SharedWorkbench) -> (Value, Value) {
    let (settings, _) = shared.agent_call("state_options_settings", json!({}));
    let found = settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&json!("editor.last-zoom")))).cloned();
    let of = |field: &str| found.as_ref().and_then(|setting| setting.get(field)).cloned().unwrap_or_default();
    (of("value"), of("page"))
}

/// Covers EDITOR-139 to EDITOR-141: the zoom of a person is remembered, an agent reads it and opens a document at it, and the zoom of the agent changes the
/// document and nothing else.
#[test]
fn serve_mcp_when_a_person_and_an_agent_zoom_should_remember_the_zoom_of_the_person_alone() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/Item.cs", "Shop/App/Price.cs"];
    let paths = names.map(|name| files.write(name, "class Any;\n").display().to_string());
    files.add_project("App", &names);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let open = |path: &str| shared.agent_call("command_file_open-file", json!({ "path": path })).1;
    let at_first = last_zoom(&shared);
    let first_failed = open(&paths[0]);
    let by_person = shared.person_runs("editor.set-zoom", &[("percent", "150")]);

    // Act
    let after_the_person = last_zoom(&shared);
    let second_failed = open(&paths[1]);
    let zoom_failed = shared.agent_call("command_editor_set-zoom", json!({ "percent": "70" })).1;
    let after_the_agent = last_zoom(&shared);
    let third_failed = open(&paths[2]);

    // Assert
    assert_eq!((first_failed, second_failed, zoom_failed, third_failed), (false, false, false, false));
    assert_eq!(by_person, CommandOutcome::Completed);
    assert_eq!(at_first, (json!(100), Value::Null), "the setting is on no page");
    assert_eq!(after_the_person.0, json!(150));
    assert_eq!(after_the_agent.0, json!(150), "the zoom of an agent is not remembered");
    let mut zooms = zooms(&shared);
    zooms.sort_by_key(Value::as_u64);
    assert_eq!(zooms, [json!(70), json!(150), json!(150)], "the agent zoomed the second document, and the third opened at the person's level");
}
