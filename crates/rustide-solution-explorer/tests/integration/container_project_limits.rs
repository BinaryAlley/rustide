//! Hostile-input tests for container projects in [`rustide_solution_explorer::SolutionExplorer`] (SETREE-046, SETREE-047): one that is broken, one that has
//! everything of a C# project and names files elsewhere, and agents that want references to it.

use std::collections::BTreeSet;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::{EvaluatedProject, PackageReference, ProjectItem, StartTarget};
use rustide_user_interface::{CHANGE_CLOSED_FILES, CommandDispatcher, DELETE_FILES, OPEN_SOLUTIONS, RUN_PROGRAMS};
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::json;

use crate::search_shell::SearchShell;

/// The container project.
const CONTAINER: &str = SampleSolutionLoad::CONTAINER_PROJECT;

/// A project that others can reference.
const LIBRARY: &str = "Sample.Library";

/// The command that adds references to a project.
const ADD_PROJECT_REFERENCE: &str = "solution-explorer.add-project-reference";

/// Gives `project` everything that a C# project can have, as a file does that MSBuild includes in every project of a folder.
fn make_a_csharp_project(project: &mut EvaluatedProject) {
    project.is_web_project = true;
    project.is_test_project = true;
    project.target_frameworks = vec!["net10.0".to_owned(), "net48".to_owned()];
    project.root_namespace = Some("Sample".to_owned());
    project.package_references = vec![PackageReference { name: "Sample.Package".to_owned(), version: Some("9.9.9".to_owned()) }];
    project.project_references = vec![SampleSolutionLoad::new().project_path(LIBRARY).to_string_lossy().into_owned()];
    project.start_target = Some(StartTarget {
        command: "a-container-engine".to_owned(),
        arguments: vec!["up".to_owned()],
        working_directory: String::new(),
        is_console_program: true,
    });
}

/// Returns the shell with a solution whose container project was evaluated and then changed by `change`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with(change: impl FnOnce(&mut EvaluatedProject)) -> Result<SearchShell, String> {
    let mut shell = SearchShell::new()?;
    shell.load = SampleSolutionLoad::with_container_project();
    shell.open_solution();
    shell.load.finish_everything();
    shell.load.evaluate_changed_project(CONTAINER, &["compose.yml"], |project| {
        project.is_sdk_style = false;
        change(project);
    });
    shell.context.run_until_parked();
    Ok(shell)
}

/// Covers SETREE-046 and SETREE-047: whatever the evaluation found, the row says that it is a container project, and it has no node for what it depends on.
#[test]
fn rows_when_a_container_project_has_everything_of_a_csharp_project_should_still_show_a_container_project() {
    // Arrange
    let shell = shell_with(make_a_csharp_project).expect("the shell can be set up");

    // Act
    let outcome = shell.run_on("solution-explorer.expand-all-descendants", CONTAINER);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.row(CONTAINER).and_then(|row| row.get("kind").cloned()), Some(json!("Project(Container)")));
    let own_rows: Vec<String> =
        shell.rows().into_iter().skip_while(|row| row.trim_start() != CONTAINER).skip(1).take_while(|row| row.starts_with("    ")).collect();
    assert_eq!(own_rows, ["    compose.yml"]);
}

/// Covers SETREE-046: files elsewhere, names that are no paths and very many files are only names. Showing them opens nothing and keeps no other project from
/// being shown.
#[test]
fn rows_when_a_container_project_names_hostile_files_should_open_nothing() {
    // Arrange
    let names = ["/elsewhere/secret.yml", "C:\\elsewhere\\secret.yml", "\\\\server.invalid\\share\\secret.yml", "", "..", "a\u{0}b.yml", "compose.yml:stream"];
    let item = |path: String, parent: Option<&str>| ProjectItem { item_type: "None".to_owned(), path, link: None, dependent_upon: parent.map(str::to_owned) };
    let shell = shell_with(|project| {
        project.items.extend(names.map(|name| item(name.to_owned(), Some(name))));
        project.items.extend((0..20_000).map(|number| item(format!("/elsewhere/{number}.yml"), Some("compose.yml"))));
    })
    .expect("the shell can be set up");

    // Act
    shell.run_on("solution-explorer.expand-all-descendants", CONTAINER);

    // Assert
    assert_eq!(shell.opened(), Vec::<String>::new());
    let rows = shell.rows();
    assert!(rows.iter().any(|row| row.trim_start() == LIBRARY), "the other projects are there");
    assert!(rows.iter().any(|row| row.trim_start() == "compose.yml"), "its own file is there");
}

/// Covers SETREE-046 and SETREE-047: a container project that cannot be evaluated is refused references too, and the other projects stay as they are.
#[test]
fn add_project_reference_when_the_container_project_is_broken_should_be_refused() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.load = SampleSolutionLoad::with_container_project();
    shell.open_solution();
    shell.load.finish_everything();
    shell.load.fail_project(CONTAINER);
    shell.context.run_until_parked();
    let library = shell.key(LIBRARY);

    // Act
    let outcome = shell.run(ADD_PROJECT_REFERENCE, &[("node", &library), ("projects", CONTAINER)]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.opened(), Vec::<String>::new());
    assert!(!library.is_empty(), "the other projects are there");
}

/// Covers SETREE-047 for agents: also one with every permission gets no reference to a container project or from it, however it names the project.
#[test]
fn add_project_reference_when_an_agent_involves_a_container_project_should_be_refused() {
    // Arrange
    let shell = shell_with(make_a_csharp_project).expect("the shell can be set up");
    let (container, library) = (shell.key(CONTAINER), shell.key(LIBRARY));
    let path = shell.load.project_path(CONTAINER).to_string_lossy().into_owned();
    let other_case = path.replace(".dcproj", ".DCPROJ");
    let cases = [(&container, LIBRARY), (&library, CONTAINER), (&library, &path), (&library, &other_case)];
    let permissions = BTreeSet::from([CHANGE_CLOSED_FILES.name, DELETE_FILES.name, OPEN_SOLUTIONS.name, RUN_PROGRAMS.name]);

    for (node, project) in cases {
        // Act
        let arguments = CommandArguments::default().with("node", node.as_str()).with("projects", project);
        let outcome = shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), permissions.clone(), |agent_app| {
                CommandDispatcher::run(CommandId::new(ADD_PROJECT_REFERENCE), &arguments, agent_app)
            })
        });
        shell.context.run_until_parked();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "node: {node}, project: {project}, {outcome:?}");
        assert_eq!(shell.opened(), Vec::<String>::new(), "node: {node}, project: {project}");
    }
}
