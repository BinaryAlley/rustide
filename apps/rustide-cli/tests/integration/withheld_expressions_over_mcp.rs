//! Behavior test of AGENTS.md rule 62 for what the window Find in Files tells an agent of a text that is withheld from it (DEBUGRUN-082, FINDFILES-062).

use rustide_user_interface::{OutputService, READ_PROGRAM_OUTPUT};
use rustide_workspace::{OutputEntry, fixtures::SolutionOnDisk};
use serde_json::json;

use crate::find_in_files_over_mcp::SharedWorkbench;

/// Covers DEBUGRUN-082: a person takes a selection of a withheld output into the window Find in Files, which is an expression or is none. Through MCP the agent
/// reads the same state of the window for both.
///
/// What is wrong: `isEnabled` of the buttons that search tells it.
#[test]
fn serve_mcp_when_the_withheld_text_is_no_expression_should_not_tell_the_agent() {
    // Arrange
    let [valid, invalid] = ["carts", "cart("].map(|selected| {
        let shared = SharedWorkbench::new(&SolutionOnDisk::new(), Vec::new()).expect("the workbench can be made");
        let output = shared.update(|app| OutputService::register_sensitive(app, "Private", &READ_PROGRAM_OUTPUT)).expect("the name is free");
        output.append([OutputEntry { text: selected.to_owned(), project_number: None, message: None }]);
        shared.open_window();
        shared.person_runs("output.select-source", &[("name", "Private")]);
        shared.person_runs("view.output", &[]);
        shared.person_runs("edit.select-all", &[]);
        shared.person_runs("edit.quick-find", &[]);
        shared.person_runs("quick-find.set-choice", &[("choice", "useRegularExpressions"), ("value", "true")]);
        shared.person_runs("quick-find.find-in-files", &[]);
        shared
    });

    // Act
    let [of_valid, of_invalid] = [&valid, &invalid].map(|shared| shared.agent_call("state_find-in-files_window", json!({})));

    // Assert
    assert!(!of_valid.1 && of_valid.0.to_string().contains(READ_PROGRAM_OUTPUT.name), "the text is not withheld: {of_valid:?}");
    assert_eq!(of_valid, of_invalid);
}
