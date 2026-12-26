//! Behavior test of AGENTS.md rules 61 to 63 for Add > Existing Project: an agent adds a project through MCP alone, once the user allowed it, and only from the
//! folders it may use (NEWPROJ-055, NEWPROJ-056, NEWPROJ-068).

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::SharedWorkbench;

/// The tool that adds a project.
const ADD_PROJECT: &str = "command_file_add-existing-project";

/// The tool that reads the last additions.
const ADDITIONS: &str = "state_new-project_additions";

/// Creates a solution with the project `App`, beside which the project `Library` lies in the solution's folder, and `Shared` and `Given` outside of it.
fn solution_with_projects_beside_it() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.add_project("App", &[]);
    for path in ["Shop/Library/Library.csproj", "Outside/Shared/Shared.csproj", "Given/Given.csproj"] {
        files.write(path, "<Project Sdk=\"Microsoft.NET.Sdk\" />");
    }
    files
}

/// Switches MCP and its permission to open solutions on in the options window, as only the user can, and returns whether that worked.
pub(crate) fn allow_opening_solutions(shared: &SharedWorkbench) -> bool {
    let steps: [(&'static str, &[(&str, &str)]); 6] = [
        ("tools.options", &[("page", "mcp.general")]),
        ("options.set-value", &[("setting", "mcp.enabled"), ("value", "true")]),
        ("options.accept", &[]),
        ("tools.options", &[("page", "mcp.dangerous-actions")]),
        ("options.set-value", &[("setting", "mcp.allow-open-solutions"), ("value", "true")]),
        ("options.accept", &[]),
    ];
    steps.iter().all(|(command, pairs)| shared.person_runs(command, pairs) == CommandOutcome::Completed)
}

/// Covers NEWPROJ-055, NEWPROJ-056 and NEWPROJ-068: without the permission nothing is added. With it, projects in the folder of the solution and in a folder
/// that the agent was given are added, others are not, and the agent reads what became of each.
#[test]
fn serve_mcp_when_an_agent_adds_projects_should_add_those_in_its_folders_once_it_is_allowed() {
    // Arrange
    let files = solution_with_projects_beside_it();
    let shared = SharedWorkbench::new(&files, vec![files.path("Given")]).expect("the workbench can be created");
    let before = fs::read_to_string(files.solution_path()).unwrap_or_default();
    let given = files.path("Given/Given.csproj").to_string_lossy().into_owned();
    let outside = files.path("Outside/Shared/Shared.csproj").to_string_lossy().into_owned();

    // Act
    let not_allowed = shared.agent_call(ADD_PROJECT, json!({ "path": "Library/Library.csproj" }));
    let after_refusal = fs::read_to_string(files.solution_path()).unwrap_or_default();
    let is_allowed = allow_opening_solutions(&shared);
    let without_path = shared.agent_call(ADD_PROJECT, json!({}));
    let refused = shared.agent_call(ADD_PROJECT, json!({ "path": outside }));
    let added = shared.agent_call(ADD_PROJECT, json!({ "path": "Library/Library.csproj" }));
    let added_given = shared.agent_call(ADD_PROJECT, json!({ "path": given }));
    let again = shared.agent_call(ADD_PROJECT, json!({ "path": "App/App.csproj" }));
    let (state, _) = shared.agent_call(ADDITIONS, json!({}));

    // Assert
    assert!(not_allowed.1 && not_allowed.0.to_string().contains("Open Solutions"), "{not_allowed:?}");
    assert_eq!(after_refusal, before);
    assert!(is_allowed, "the user can switch the permission on");
    assert!(without_path.1 && refused.1, "{without_path:?} {refused:?}");
    assert!(!added.1 && !added_given.1 && !again.1, "{added:?} {added_given:?} {again:?}");
    let additions = state["additions"].as_array().cloned().unwrap_or_default();
    let results: Vec<&Value> = additions.iter().map(|addition| &addition["result"]).collect();
    assert_eq!(results, [&json!("succeeded"), &json!("succeeded"), &json!("failed")], "{state}");
    let text = fs::read_to_string(files.solution_path()).unwrap_or_default();
    assert!(text.contains("Library/Library.csproj") && text.contains("../Given/Given.csproj") && !text.contains("Shared"), "{text}");
}
