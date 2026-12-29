//! Integration tests for the rows of the context menus whose work other features do (SECTX-045), with stand-ins for those features.

use std::{cell::RefCell, path::Path, rc::Rc};

use rustide_commands::{Command, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_user_interface::CommandDispatcher;
use serde_json::json;

use crate::search_shell::{SOLUTION_ROW, SearchShell};

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// The command that goes from a reference to its project.
const NAVIGATE_TO_PROJECT: &str = "solution-explorer.navigate-to-project";

/// The arguments that the features give these commands.
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "project", description: "The project file.", kind: ParameterKind::Path, is_required: false },
    CommandParameter { name: "file", description: "The source file.", kind: ParameterKind::Path, is_required: false },
    CommandParameter { name: "page", description: "The page.", kind: ParameterKind::Text, is_required: false },
];

/// The commands of other features that the rows run and the shell does not have. That of the Test Explorer is a placeholder of the shell.
const OF_OTHER_FEATURES: [&str; 7] =
    ["test.run-all", "test.run", "debug.start", "debug.start-without-debugging", "debug.step-into", "packages.manage", "packages.show-page"];

/// The rows that need another feature.
const ROWS: [&str; 6] = [
    "solution-explorer.run-tests",
    "solution-explorer.show-in-test-explorer",
    "solution-explorer.start-new-instance",
    "solution-explorer.start-without-debugging",
    "solution-explorer.step-into-new-instance",
    "solution-explorer.update-packages",
];

/// The commands that were run, each with the name of the file that it was given, or the page.
type Runs = Rc<RefCell<Vec<(&'static str, Option<String>)>>>;

/// Registers stand-ins for the commands `ids`, which end as `result` says, and returns what they are run with.
///
/// # Panics
///
/// Panics when one is registered already, which makes the test fail.
fn register_stand_ins(shell: &SearchShell, ids: &[&'static str], result: &Result<(), String>) -> Runs {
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
                    let named = file.map(|name| name.to_string_lossy().into_owned()).or_else(|| arguments.get("page").map(str::to_owned));
                    recorded.borrow_mut().push((id, named));
                    end.clone()
                })),
            )
        });
        assert_eq!(registered.map_err(|error| error.to_string()), Ok(()), "the stand-in for {id} registers");
    }
    runs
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
