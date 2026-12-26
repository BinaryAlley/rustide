//! Behavior tests for restores that others have a part in: agents that write project files (RESTORE-043), builds that restore themselves (RESTORE-044), and
//! other features that ask for one (RESTORE-045).

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::{BuildOutcome, RestoreChoice};
use rustide_user_interface::{CommandDispatcher, Evaluations, restore_packages};
use rustide_workspace::{AgentChange, EvaluationWork};
use serde_json::json;

use crate::{
    build_shell::BUILD_SOLUTION,
    debugging_shell::is_refused,
    restoring_shell::{RESTORE, RESTORING, RestoringShell},
};

/// The beginning of what the status bar says while Rustide waits for a person (MCPOPTIONS-065).
const WAITING: &str = "Rustide has not read the projects again";

/// An agent for whom every permission is off.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Runs `work` on behalf of `origin`, and lets what it started settle.
fn run_for<T>(restoring: &RestoringShell, origin: CommandOrigin, work: impl FnOnce(&mut App) -> T) -> T {
    let result = restoring.shell.context.update(|app| CommandDispatcher::run_for(app, origin, work));
    restoring.shell.context.run_until_parked();
    result
}

/// Opens the solution, of which an agent changes the project `Shop.Web` before its tree is complete.
fn open_with_a_project_of_an_agent() -> Result<RestoringShell, String> {
    let restoring = RestoringShell::new(&["Shop.Web"])?;
    restoring.start_opening()?;
    restoring.evaluate("Shop.Web");
    let written = AgentChange::of_files([restoring.project_path("Shop.Web")]);
    run_for(&restoring, AGENT, |app| drop(Evaluations::note_writing(app, written)));
    restoring.finish_load();
    Ok(restoring)
}

/// Covers RESTORE-043: restoring runs what the project files say, so Rustide does not do it by itself with one that an agent wrote.
#[test]
fn open_solution_when_an_agent_wrote_a_project_should_wait_for_a_person() {
    // Arrange
    let restoring = open_with_a_project_of_an_agent().expect("the solution opens");
    let has_waited = restoring.starts_nothing();
    let said = restoring.shell.status_bar();

    // Act
    let outcome = restoring.shell.run(RESTORE);

    // Assert
    assert!(has_waited, "it was restored without a person");
    assert!(said.starts_with(WAITING), "the status bar says: {said}");
    assert_eq!(outcome, CommandOutcome::Completed);
    let mut restore = restoring.take_restore().expect("a person has it restored");
    restoring.succeed(&mut restore).expect("the restore ends");
    assert!(restoring.starts_nothing(), "it was restored twice");
}

/// Covers RESTORE-043: anything else for which a person has the projects read lets the restore go on by itself.
#[test]
fn open_solution_when_a_person_goes_on_should_restore_what_has_waited() {
    // Arrange
    let restoring = open_with_a_project_of_an_agent().expect("the solution opens");
    assert!(restoring.starts_nothing(), "it was restored without a person");

    // Act
    run_for(&restoring, CommandOrigin::User, |app| {
        restoring.shell.solution.update(app, |service, context| service.set_configuration_pair("Release", "Any CPU", context));
    });

    // Assert
    let restored = restoring.take_restore().map(|_| ());
    assert_eq!((restored, &restoring.state()["startedBy"], restoring.shell.status_bar()), (Ok(()), &json!("opening"), RESTORING.to_owned()));
}

/// Covers RESTORE-043 and RESTORE-020: a person who has the solution built has not seen what an agent writes while the build waits for a restore.
#[test]
fn build_solution_when_an_agent_writes_while_it_waits_should_not_take_that_as_seen() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");
    let started = run_for(&restoring, CommandOrigin::User, |app| CommandDispatcher::run(CommandId::new(BUILD_SOLUTION), &CommandArguments::default(), app));
    let written = AgentChange::of_files([restoring.project_path("Shop.Web")]);

    // Act
    run_for(&restoring, AGENT, |app| drop(Evaluations::note_writing(app, written)));
    restoring.succeed(&mut restore).expect("the restore ends");
    let build = restoring.shell.take_started_build().map(|played| played.request.restore);

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. } | CommandOutcome::Completed), "{started:?}");
    assert_eq!(build.ok(), Some(RestoreChoice::LeaveOut));
    let is_waiting = restoring.shell.context.update(|app| Evaluations::clear_for_rustide(app, EvaluationWork::Load).is_err());
    assert!(is_waiting, "what the agent wrote counts as seen by the person");
}

/// Covers RESTORE-044: a build that restores itself brings the packages too, and the language services hear of them. Nothing is restored twice.
#[test]
fn build_solution_when_it_brings_packages_should_load_the_language_services_again() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut failed = restoring.open_and_restore().expect("the packages are restored");
    failed.send_outputs(0, vec![restoring.package_error("Shop.Web", "not found")]).expect("the engine reads");
    restoring.end(&mut failed, BuildOutcome::Failed).expect("the restore ends");
    assert!(restoring.shell.wait_until_shown(|shell| !shell.entries().is_empty()), "the error was never shown");
    let mut build = restoring.shell.start_build().expect("the build starts");
    let entries_during_build = restoring.shell.wait_until_shown(|shell| shell.entries().is_empty());

    // Act
    restoring.write_all_results().expect("the files can be written");
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");

    // Assert
    assert_eq!((build.request.restore, restoring.shell.wait_for_end().as_str()), (RestoreChoice::Run, "succeeded"));
    assert!(entries_during_build, "the errors of the restore stay although the build restores");
    assert!(restoring.starts_nothing(), "it was restored twice");
    assert!(restoring.languages.try_next_start().is_some(), "the language services were not loaded again");
}

/// Covers RESTORE-044 and RESTORE-012: a build that brought nothing changes nothing for the language services.
#[test]
fn build_solution_when_nothing_was_missing_should_not_load_the_language_services_again() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution loads");
    restoring.shell.settle();
    let mut build = restoring.shell.start_build().expect("the build starts");

    // Act
    build.send_response(BuildOutcome::Succeeded, [0, 0, 1, 0]).expect("the engine reads");

    // Assert
    assert_eq!(restoring.shell.wait_for_end(), "succeeded");
    restoring.shell.settle();
    assert!(restoring.languages.try_next_start().is_none(), "the language services were loaded again for nothing");
}

/// Covers RESTORE-001 and RESTORE-031: a build that was started before Rustide could look, and that does not restore, only puts the restore off.
#[test]
fn open_solution_when_a_build_without_a_restore_comes_first_should_restore_afterwards() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.choose("packages.restore-before-build", false);
    restoring.start_opening().expect("the solution file can be read");
    let mut build = restoring.shell.start_build().expect("the build starts");
    restoring.evaluate("Shop.Web");
    restoring.finish_load();
    let has_waited = restoring.starts_nothing();

    // Act
    build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");

    // Assert
    assert_eq!(restoring.shell.wait_for_end(), "failed");
    assert!(has_waited, "a restore ran beside the build");
    assert!(restoring.take_restore().is_ok(), "nothing was restored after the build");
}

/// Covers RESTORE-045: a feature that added a project asks with one call. An agent without Run Programs is told what it lacks, and the call says why it cannot
/// be done while a restore runs.
#[test]
fn restore_packages_when_a_feature_asks_should_restore_or_say_why_not() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution loads");
    restoring.shell.settle();

    // Act
    let for_agent = run_for(&restoring, AGENT, restore_packages);
    let has_waited = restoring.starts_nothing();
    let for_person = run_for(&restoring, CommandOrigin::User, restore_packages);
    let during_restore = run_for(&restoring, CommandOrigin::User, restore_packages);

    // Assert
    let refusal = for_agent.expect_err("an agent without Run Programs restores nothing");
    assert!(is_refused(&CommandOutcome::Failed { message: refusal.clone() }), "{refusal}");
    assert!(has_waited, "something was started for the agent");
    assert_eq!(for_person, Ok(()));
    assert!(during_restore.is_err_and(|reason| reason.contains("already")), "a second one was started");
    assert_eq!(restoring.shell.status_bar(), RESTORING);
    assert!(restoring.take_restore().is_ok(), "nothing was restored");
}
