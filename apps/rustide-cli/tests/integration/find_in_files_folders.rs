//! Behavior tests for Find in Files with an agent that was given folders beside the one of the solution (FINDFILES-064, MCPOPTIONS-059).

use serde_json::json;

use crate::find_in_files_over_mcp::{FIND_ALL, SharedWorkbench, solution_that_leads_outside};

/// Covers FINDFILES-064 and AGENTS.md rule 63: a folder that the agent's server was given is searched as well, so it is the folder that counts and not the
/// solution.
#[test]
fn serve_mcp_when_the_agent_was_given_the_folder_outside_should_search_it_too() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, vec![files.path("Outside")]).expect("the workbench can be made");

    // Act
    let (searched, search_failed) = shared.agent_call(FIND_ALL, json!({ "text": "Total", "lookIn": "entire-solution" }));

    // Assert
    assert!(!search_failed, "{searched}");
    assert_eq!(shared.found_files(), ["Cart.cs", "Shared.cs"]);
}

/// Covers FINDFILES-064: an agent that was given the folder goes to the results in it.
#[test]
fn serve_mcp_when_an_agent_goes_to_a_result_in_a_folder_it_was_given_should_open_the_file() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, vec![files.path("Elsewhere"), files.path("Outside")]).expect("the workbench can be made");
    shared.person_runs("find-in-files.find-all", &[("text", "Total"), ("lookIn", "entire-solution")]);
    let found = shared.results()["results"].as_array().cloned().unwrap_or_default();

    for item in &found {
        // Act
        let (answer, has_failed) = shared.agent_call("command_find-in-files_go-to-result", json!({ "result": item["id"].to_string() }));

        // Assert
        assert!(!has_failed, "{}: {answer}", item["path"]);
        assert!(shared.open_documents().iter().any(|open| item["path"] == open.as_str()), "{}", item["path"]);
    }
    assert_eq!(found.len(), 3);
}
