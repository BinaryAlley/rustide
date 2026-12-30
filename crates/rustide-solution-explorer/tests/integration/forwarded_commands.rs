//! Integration tests for the rows of the context menus whose work other features do (SECTX-045), with stand-ins for those features.

use std::{cell::RefCell, path::Path, rc::Rc};

use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandOutcome, CommandParameter, ParameterKind, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, RUN_PROGRAMS};
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::{Value, json};

use crate::search_shell::{SOLUTION_ROW, SearchShell};

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// The command that removes what a node stands for.
const REMOVE: &str = "solution-explorer.remove";

/// The command that goes from a reference to its project.
const NAVIGATE_TO_PROJECT: &str = "solution-explorer.navigate-to-project";

/// The arguments that the features give these commands.
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "project", description: "The project file.", kind: ParameterKind::Path, is_required: false },
    CommandParameter { name: "file", description: "The source file.", kind: ParameterKind::Path, is_required: false },
    CommandParameter { name: "page", description: "The page.", kind: ParameterKind::Text, is_required: false },
    CommandParameter { name: "package", description: "The package.", kind: ParameterKind::Text, is_required: false },
    CommandParameter { name: "projects", description: "The project files.", kind: ParameterKind::Text, is_required: false },
];

/// The commands of other features that the rows run and the shell does not have, or has as a placeholder that a stand-in can replace. That of the Test
/// Explorer is one of the latter and is left alone.
const OF_OTHER_FEATURES: [&str; 14] = [
    "build.build-solution",
    "build.rebuild-solution",
    "build.clean-solution",
    "build.build-project",
    "build.rebuild-project",
    "build.clean-project",
    "build.pack",
    "test.run-all",
    "test.run",
    "debug.start",
    "debug.start-without-debugging",
    "debug.step-into",
    "packages.manage",
    "packages.show-page",
];

/// The rows that need another feature.
const ROWS: [&str; 12] = [
    "solution-explorer.rebuild-solution",
    "solution-explorer.clean-solution",
    "solution-explorer.build",
    "solution-explorer.rebuild",
    "solution-explorer.clean",
    "solution-explorer.pack",
    "solution-explorer.run-tests",
    "solution-explorer.show-in-test-explorer",
    "solution-explorer.start-new-instance",
    "solution-explorer.start-without-debugging",
    "solution-explorer.step-into-new-instance",
    "solution-explorer.update-packages",
];

/// The commands that were run, each with the name of the file that it was given, the page, the package, or the names of the project files, which it was given
/// by their full paths.
pub(crate) type Runs = Rc<RefCell<Vec<(&'static str, Option<String>)>>>;

/// Registers stand-ins for the commands `ids`, which end as `result` says, and returns what they are run with.
///
/// # Panics
///
/// Panics when one is registered already, which makes the test fail.
pub(crate) fn register_stand_ins(shell: &SearchShell, ids: &[&'static str], result: &Result<(), String>) -> Runs {
    let runs = Runs::default();
    for &id in ids {
        let (recorded, end) = (Rc::clone(&runs), result.clone());
        let command = Command::new(CommandId::new(id), "Stand-in").with_parameters(PARAMETERS);
        let registered = shell.context.update(|app| {
            CommandDispatcher::register(
                app,
                command,
                Some(Rc::new(move |arguments, _| {
                    let file = arguments.get("project").or_else(|| arguments.get("file")).and_then(|path| Path::new(path).file_name());
                    let other = arguments.get("page").or_else(|| arguments.get("package")).map(str::to_owned);
                    let named = file.map(|name| name.to_string_lossy().into_owned()).or(other).or_else(|| arguments.get("projects").map(names_of));
                    recorded.borrow_mut().push((id, named));
                    end.clone()
                })),
            )
        });
        assert_eq!(registered.map_err(|error| error.to_string()), Ok(()), "the stand-in for {id} registers");
    }
    runs
}

/// Returns the file names of the project files that `projects` lists by their full paths, separated by semicolons and sorted. One that is no full path is
/// marked with a question mark.
fn names_of(projects: &str) -> String {
    let mut names: Vec<String> = projects
        .split(';')
        .map(|project| {
            let path = Path::new(project);
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if path.parent().is_some_and(|folder| folder.components().count() > 1) { name.into_owned() } else { format!("{name}?") }
        })
        .collect();
    names.sort();
    names.join(";")
}

/// Covers SECTX-045, SECTX-012 and BUILD-003: Build, Rebuild, Clean and Pack of a project name it by its file, whichever project is the current one.
#[test]
fn build_when_run_on_a_project_should_build_that_project() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let runs = register_stand_ins(&shell, &OF_OTHER_FEATURES, &Ok(()));
    let cases = [
        ("solution-explorer.build", "build.build-project"),
        ("solution-explorer.rebuild", "build.rebuild-project"),
        ("solution-explorer.clean", "build.clean-project"),
        ("solution-explorer.pack", "build.pack"),
    ];

    for (row, built) in cases {
        // Act
        let outcome = shell.run_on(row, "Sample.Library");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {row}");
        assert_eq!(*runs.borrow(), [(built, Some("Sample.Library.csproj".to_owned()))], "case: {row}");
        runs.borrow_mut().clear();
    }
}

/// Covers SECTX-045 and SECTX-010: Rebuild Solution and Clean Solution run the commands of the Build menu, which name no project.
#[test]
fn rebuild_solution_when_run_should_rebuild_the_whole_solution() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let runs = register_stand_ins(&shell, &OF_OTHER_FEATURES, &Ok(()));

    // Act
    let outcomes = ["solution-explorer.rebuild-solution", "solution-explorer.clean-solution"].map(|row| shell.run_on(row, SOLUTION_ROW));

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(*runs.borrow(), [("build.rebuild-solution", None), ("build.clean-solution", None)]);
}

/// Covers BUILD-006 and SECTX-029: Build and Rebuild of a solution folder are for all projects in it, at any depth, and a folder without one builds nothing.
#[test]
fn build_when_run_on_a_solution_folder_should_build_every_project_in_it() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.load = SampleSolutionLoad::with_project_in_folders();
    shell.open_solution();
    shell.load.finish_everything();
    shell.context.run_until_parked();
    let runs = register_stand_ins(&shell, &OF_OTHER_FEATURES, &Ok(()));

    for (row, built) in [("solution-explorer.build", "build.build-project"), ("solution-explorer.rebuild", "build.rebuild-project")] {
        // Act
        let of_the_outer = shell.run_on(row, "outer");
        let without_projects = shell.run_on(row, "docs");

        // Assert
        assert_eq!(of_the_outer, CommandOutcome::Completed, "case: {row}");
        assert!(matches!(&without_projects, CommandOutcome::Failed { message } if message.contains("docs")), "case: {row}: {without_projects:?}");
        assert_eq!(*runs.borrow(), [(built, Some("Sample.Library.csproj".to_owned()))], "case: {row}");
        runs.borrow_mut().clear();
    }
}

/// Covers SECTX-045 and SECTX-026: the tests of the solution are all, those of a project and of a file are named by its path, and a folder has none.
#[test]
fn run_tests_when_run_should_run_the_tests_of_the_node() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let runs = register_stand_ins(&shell, &OF_OTHER_FEATURES, &Ok(()));
    shell.run_on("solution-explorer.expand-all-descendants", "Sample.Library.Tests");

    // Act
    let outcomes = [SOLUTION_ROW, "Sample.Library.Tests", "OrderServiceTests.cs"].map(|text| shell.run_on("solution-explorer.run-tests", text));
    let of_a_folder = shell.run_on("solution-explorer.run-tests", "docs");

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(matches!(&of_a_folder, CommandOutcome::Failed { message } if message.contains("docs")), "{of_a_folder:?}");
    let expected =
        [("test.run-all", None), ("test.run", Some("Sample.Library.Tests.csproj".to_owned())), ("test.run", Some("OrderServiceTests.cs".to_owned()))];
    assert_eq!(*runs.borrow(), expected);
}

/// Covers SECTX-045 and SECTX-027: each row of Debug starts the project of the node in its own way, whichever is the startup project.
#[test]
fn start_new_instance_when_run_should_start_the_project_of_the_node() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let runs = register_stand_ins(&shell, &OF_OTHER_FEATURES, &Ok(()));
    let cases = [
        ("solution-explorer.start-new-instance", "debug.start"),
        ("solution-explorer.start-without-debugging", "debug.start-without-debugging"),
        ("solution-explorer.step-into-new-instance", "debug.step-into"),
    ];

    for (row, started) in cases {
        // Act
        let outcome = shell.run_on(row, "Sample.App");
        let of_a_folder = shell.run_on(row, "docs");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {row}");
        assert!(matches!(&of_a_folder, CommandOutcome::Failed { message } if message.contains("docs")), "case: {row}: {of_a_folder:?}");
        assert_eq!(*runs.borrow(), [(started, Some("Sample.App.csproj".to_owned()))], "case: {row}");
        runs.borrow_mut().clear();
    }
}

/// Covers SECTX-045, SECTX-016 and SECTX-034: Update... opens the NuGet window of the project at its updates.
#[test]
fn update_packages_when_run_should_show_the_updates_of_the_project() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let runs = register_stand_ins(&shell, &OF_OTHER_FEATURES, &Ok(()));

    // Act
    let outcome = shell.run_on("solution-explorer.update-packages", "Sample.App");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let expected = [("packages.manage", Some("Sample.App.csproj".to_owned())), ("packages.show-page", Some("updates".to_owned()))];
    assert_eq!(*runs.borrow(), expected);
}

/// Covers SECTX-045 and AGENTS.md rules 30 and 60: a row whose feature is not installed is dimmed and does not look as if it worked; with the feature it can be
/// chosen.
#[test]
fn rows_when_their_feature_is_not_installed_should_be_disabled_and_fail() {
    // Arrange
    let without = SearchShell::with_solution().expect("the shell can be set up");
    let with = SearchShell::with_solution().expect("the shell can be set up");
    register_stand_ins(&with, &OF_OTHER_FEATURES, &Ok(()));
    let is_enabled = |shell: &SearchShell, id: &'static str| shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)));

    for id in ROWS {
        // Act
        let outcome = without.run_on(id, "Sample.App");

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {id}: {outcome:?}");
        assert!(!is_enabled(&without, id), "case: {id}");
        assert_eq!(is_enabled(&with, id), id != "solution-explorer.show-in-test-explorer", "case: {id}");
    }
}

/// Covers SECTX-045 and AGENTS.md rule 30: when the other feature refuses, the row fails with its reason.
#[test]
fn rows_when_the_feature_refuses_should_fail_with_the_reason() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    register_stand_ins(&shell, &OF_OTHER_FEATURES, &Err("A build is running.".to_owned()));

    for id in ROWS.into_iter().filter(|id| *id != "solution-explorer.show-in-test-explorer") {
        // Act
        let outcome = shell.run_on(id, "Sample.App");

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("A build is running.")), "case: {id}: {outcome:?}");
    }
}

/// Returns the key of the package that Sample.App references in the tree of `shell`, with its name.
///
/// # Panics
///
/// Panics when there is none, which makes the test fail.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn package_of(shell: &SearchShell) -> (String, String) {
    shell.run_on("solution-explorer.expand-all-descendants", "Sample.App");
    let rows = shell.state().get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let package = rows.iter().find(|row| row.get("kind") == Some(&json!("Dependency(Packages)"))).expect("the project references a package");
    let text_of = |field: &str| package.get(field).and_then(Value::as_str).unwrap_or_default();
    (text_of("key").to_owned(), text_of("text").split(" (").next().unwrap_or_default().to_owned())
}

/// Covers REFS-023: Remove on a package uninstalls it in the NuGet window of its project, by the command of the feature with that window.
#[test]
fn remove_when_a_package_is_selected_should_uninstall_it() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let runs = register_stand_ins(&shell, &["packages.manage", "packages.uninstall"], &Ok(()));
    let (key, name) = package_of(&shell);
    shell.run(SELECT_NODE, &[("node", &key)]);
    let is_enabled = |id| shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)));

    // Act
    let enabled = (is_enabled(REMOVE), is_enabled("solution-explorer.delete"));
    let outcome = shell.run(REMOVE, &[]);

    // Assert
    assert_eq!((enabled, outcome), ((true, false), CommandOutcome::Completed), "Del runs Remove there and not Delete");
    let expected = [("packages.manage", Some("Sample.App.csproj".to_owned())), ("packages.uninstall", Some(name.clone()))];
    assert_eq!(*runs.borrow(), expected);
    assert!(!name.is_empty() && !name.contains(char::is_whitespace), "{name}");
}

/// Covers REFS-023 and AGENTS.md rules 30 and 60: without a feature that uninstalls packages the row is disabled and says why nothing happens.
#[test]
fn remove_when_nothing_uninstalls_packages_should_be_disabled_and_fail() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let (key, _) = package_of(&shell);
    shell.run(SELECT_NODE, &[("node", &key)]);

    // Act
    let is_enabled = shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(REMOVE)));
    let outcome = shell.run(REMOVE, &[("node", &key)]);

    // Assert
    assert!(!is_enabled);
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("removes packages")), "{outcome:?}");
}

/// Covers REFS-023 and REFS-051: an agent needs for a package exactly what the command names that uninstalls it, and Delete Files for a reference.
#[test]
fn remove_when_an_agent_wants_it_should_need_what_the_kind_of_node_needs() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let uninstall = Command::new(CommandId::new("packages.uninstall"), "Stand-in")
        .with_parameters(PARAMETERS)
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
    let registered = shell.context.update(|app| CommandDispatcher::register(app, uninstall, Some(Rc::new(|_, _| Ok(())))));
    let (package, _) = package_of(&shell);
    let rows = shell.state()["rows"].as_array().cloned().unwrap_or_default();
    let reference = rows.iter().find(|row| row["kind"] == json!("Dependency(Projects)")).and_then(|row| row["key"].as_str()).unwrap_or_default().to_owned();
    let needs_of = |key: &str| {
        shell.context.read(|app| {
            let command = CommandDispatcher::command(app, CommandId::new(REMOVE)).expect("the command is registered");
            let needs = CommandDispatcher::agent_needs(app, &command, &CommandArguments::default().with("node", key));
            needs.map(|permissions| permissions.iter().map(|permission| permission.name).collect::<Vec<_>>())
        })
    };

    // Act
    let needs = [package.as_str(), reference.as_str()].map(needs_of);

    // Assert
    assert_eq!(registered.map_err(|error| error.to_string()), Ok(()));
    assert_eq!(needs, [Ok(vec![RUN_PROGRAMS.name]), Ok(vec![DELETE_FILES.name])]);
}

/// Covers SECTX-033 and SECTX-045: a reference leads to its project, which is selected. What is no reference leads nowhere.
#[test]
fn navigate_to_project_when_run_on_a_reference_should_select_the_project() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    for text in ["Sample.App", "Dependencies", "Projects"] {
        shell.run_on("solution-explorer.expand-node", text);
    }
    let rows = shell.state()["rows"].as_array().cloned().unwrap_or_default();
    let is_reference = |kind: &str| kind.starts_with("Dependency(");
    let key_of = |is_wanted: &dyn Fn(&str) -> bool| {
        let row = rows.iter().find(|row| row["text"] == json!("Sample.Library") && row["kind"].as_str().is_some_and(is_wanted));
        row.and_then(|found| found["key"].as_str()).unwrap_or_default().to_owned()
    };
    let (reference, project) = (key_of(&is_reference), key_of(&|kind| kind.starts_with("Project(")));
    shell.run(SELECT_NODE, &[("node", &reference)]);

    // Act
    let outcome = shell.run(NAVIGATE_TO_PROJECT, &[]);
    let selected = shell.state()["selectedNode"].clone();
    let of_a_project = shell.run(NAVIGATE_TO_PROJECT, &[]);

    // Assert
    assert!(!reference.is_empty() && !project.is_empty(), "both have a row");
    assert_eq!((outcome, selected), (CommandOutcome::Completed, json!(project)));
    assert!(matches!(&of_a_project, CommandOutcome::Failed { message } if message.contains("not a reference")), "{of_a_project:?}");
}
