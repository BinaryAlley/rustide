//! Behavior tests for what follows once the changes of the Configuration Manager are written into the solution and project files (BUILDCONFIG-057).

use std::fs;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::CommandDispatcher;
use serde_json::Value;

use crate::restoring_shell::RestoringShell;

/// The command that saves every changed file.
const SAVE_ALL: &str = "file.save-all";

/// Opens a solution with the projects `Shop.Api` and `Shop.Core`, whose packages are there, and waits until the configurations are known.
///
/// # Errors
///
/// Returns what did not work.
fn open_shop() -> Result<RestoringShell, String> {
    let restoring = RestoringShell::new(&["Shop.Api", "Shop.Core"])?;
    restoring.write_all_results().map_err(|error| error.to_string())?;
    restoring.open()?;
    restoring.shell.settle();
    Ok(restoring)
}

/// Runs the command `name` with `arguments` and the project `project` as a person does.
fn change(restoring: &RestoringShell, name: &'static str, project: &str, arguments: &[(&'static str, &str)]) {
    let start = CommandArguments::default().with("project", restoring.project_path(project).to_string_lossy());
    let outcome = restoring.shell.run_with(name, &arguments.iter().fold(start, |all, (key, value)| all.with(*key, *value)));
    assert_eq!((outcome, has_unsaved_changes(restoring)), (CommandOutcome::Completed, Some(true)), "{name}");
}

/// Has the project `Shop.Api` built as Release where the solution is built as Debug, which is the active configuration.
fn build_api_as_release(restoring: &RestoringShell) {
    change(restoring, "build.set-project-context", "Shop.Api", &[("configuration", "Release"), ("platform", "AnyCPU"), ("build", "true")]);
}

/// Returns whether something of the configurations is not saved.
fn has_unsaved_changes(restoring: &RestoringShell) -> Option<bool> {
    restoring.shell.state("build.configurations").get("hasUnsavedChanges").and_then(Value::as_bool)
}

/// Covers BUILDCONFIG-057: the project that is built as something else in the active pair, or whose own file was written, is read again, no other is, and the
/// language services load the solution again after it.
#[test]
fn save_all_when_a_project_changed_should_read_it_again_and_load_the_language_services() {
    for case in ["another configuration in the active pair", "a new name in the project file"] {
        // Arrange
        let restoring = open_shop().expect("the solution opens");
        if case == "a new name in the project file" {
            change(&restoring, "build.create-configuration", "Shop.Api", &[("name", "Staging")]);
        } else {
            build_api_as_release(&restoring);
        }
        let was_read_before = restoring.languages.try_next_start().is_some();

        // Act
        restoring.shell.run(SAVE_ALL);
        restoring.shell.settle();
        let mut host = restoring.languages.next_start().unwrap_or_else(|| panic!("case: {case}: nothing is read again"));
        host.send_ready().expect("the client reads the host's messages");
        let load = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)));

        // Assert
        assert!(!was_read_before, "case: {case}");
        assert_eq!(has_unsaved_changes(&restoring), Some(false), "case: {case}");
        assert!(load.is_some(), "case: {case}");
        assert_eq!(host.asked_evaluations(), [restoring.project_path("Shop.Api").to_string_lossy()], "case: {case}");
    }
}

/// Covers BUILDCONFIG-057: when the solution file cannot be written, nothing is read again.
#[test]
fn save_all_when_the_file_cannot_be_written_should_read_nothing_again() {
    // Arrange
    let restoring = open_shop().expect("the solution opens");
    build_api_as_release(&restoring);
    fs::write(restoring.shell.path_of("Shop.slnx"), "<Solution>").expect("the solution file can be written");

    // Act
    restoring.shell.run(SAVE_ALL);
    restoring.shell.settle();

    // Assert
    assert_eq!(has_unsaved_changes(&restoring), Some(true));
    assert!(restoring.languages.try_next_start().is_none());
}

/// Covers BUILDCONFIG-057 and MCPOPTIONS-065: what an agent has saved is not read before a person goes on, and the status bar says so.
#[test]
fn save_all_when_an_agent_saves_should_wait_for_a_person() {
    // Arrange
    let restoring = open_shop().expect("the solution opens");
    build_api_as_release(&restoring);

    // Act
    let shell = &restoring.shell;
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| {
            CommandDispatcher::run(CommandId::new(SAVE_ALL), &CommandArguments::default(), agent_app)
        })
    });
    shell.settle();

    // Assert
    assert_eq!(has_unsaved_changes(&restoring), Some(false), "{outcome:?}");
    assert!(restoring.languages.try_next_start().is_none());
    assert!(shell.status_bar().contains("an AI agent changed files"), "{}", shell.status_bar());
}
