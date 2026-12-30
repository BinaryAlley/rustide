//! Integration tests for container projects in [`rustide_solution_explorer::SolutionExplorer`] (SETREE-046, SETREE-047).

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::json;

use crate::search_shell::SearchShell;

/// The command that adds references to a project.
const ADD_PROJECT_REFERENCE: &str = "solution-explorer.add-project-reference";

/// Returns the shell with a solution whose container project is loaded with three files. A file that MSBuild includes everywhere made it a test project.
fn shell_with_container_project() -> Result<SearchShell, String> {
    let mut shell = SearchShell::new()?;
    shell.load = SampleSolutionLoad::with_container_project();
    shell.open_solution();
    shell.load.finish_everything();
    let files = ["compose.local.yml", "compose.yml", "launchSettings.json"];
    shell.load.evaluate_changed_project(SampleSolutionLoad::CONTAINER_PROJECT, &files, |project| {
        project.is_sdk_style = false;
        project.is_test_project = true;
        project.properties_folder = None;
    });
    shell.context.run_until_parked();
    Ok(shell)
}

/// Covers SETREE-046: the row has the name without the extension and an icon of its own, and below it are the files, nested, and nothing else.
#[test]
fn expand_all_descendants_when_the_project_is_a_container_project_should_show_its_files_nested() {
    // Arrange
    let container = SampleSolutionLoad::CONTAINER_PROJECT;
    let mut shell = shell_with_container_project().expect("the shell can be set up");
    shell.run("solution-explorer.collapse-all", &[]);

    // Act
    let outcome = shell.run_on("solution-explorer.expand-all-descendants", container);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let own_rows: Vec<String> = shell.rows().into_iter().skip_while(|row| row.trim_start() != container).take(5).collect();
    let expected = ["  Sample.Compose", "    compose.yml", "      compose.local.yml", "    launchSettings.json", "  Sample.Library"];
    assert_eq!(own_rows, expected);
    let kind = shell.row(container).and_then(|row| row.get("kind").cloned());
    assert_eq!(kind, Some(json!("Project(Container)")), "agents read the kind too");
    let mut window = shell.open_window();
    assert!(window.debug_bounds("icon-container-project").is_some(), "the icon is drawn");
}

/// Covers SETREE-047: a container project gets no reference, and no other project gets one to it.
#[test]
fn add_project_reference_when_a_container_project_is_involved_should_be_refused() {
    // Arrange
    let container = SampleSolutionLoad::CONTAINER_PROJECT;
    let shell = shell_with_container_project().expect("the shell can be set up");
    let (container_key, library_key) = (shell.key(container), shell.key("Sample.Library"));
    let cases = [(container_key, "Sample.Library", "container project"), (library_key, container, container)];

    for (node, project, expected) in cases {
        // Act
        let outcome = shell.run(ADD_PROJECT_REFERENCE, &[("node", &node), ("projects", project)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(expected)), "case: {project}, {outcome:?}");
    }
}
