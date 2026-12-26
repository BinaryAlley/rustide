//! Behavior tests for restores that features ask for while another restore or a build runs (RESTORE-045 and RESTORE-054 in
//! specs/packages/restore-on-open.md). They follow what runs, once.

use std::time::SystemTime;

use rustide_host_protocol::{BuildOutcome, RestoreChoice};
use rustide_user_interface::{OPEN_SOLUTIONS, RUN_PROGRAMS, exit_rustide, restore_packages};
use serde_json::json;

use crate::{
    build_shell::{BUILD_SOLUTION, CANCEL, PlayedBuild},
    restoring_for_agents::{WAITING, run_as_agent, run_command, write_as_agent},
    restoring_shell::{CANCEL_RESTORE, RESTORE, RESTORING, RestoringShell},
};

/// Asks for the packages, as a feature does that has changed which ones the solution needs.
///
/// # Errors
///
/// Returns why that was refused.
pub(crate) fn ask(restoring: &RestoringShell) -> Result<(), String> {
    let asked = restoring.shell.context.update(restore_packages);
    restoring.shell.context.run_until_parked();
    asked
}

/// Opens the solution, whose packages are missing, and asks for them while they are restored. Returns the restore that runs.
///
/// # Errors
///
/// Returns what did not happen.
pub(crate) fn ask_during_a_restore() -> Result<(RestoringShell, PlayedBuild), String> {
    let restoring = RestoringShell::new(&["Shop.Core", "Shop.Web"])?;
    let restore = restoring.open_and_restore()?;
    ask(&restoring)?;
    Ok((restoring, restore))
}

/// Opens the solution, whose packages are there, and asks for them while it is built. Returns the build that runs.
///
/// # Errors
///
/// Returns what did not happen.
fn ask_during_a_build() -> Result<(RestoringShell, PlayedBuild), String> {
    let restoring = RestoringShell::new(&["Shop.Web"])?;
    restoring.write_all_results().map_err(|error| error.to_string())?;
    restoring.open()?;
    restoring.shell.settle();
    let build = restoring.shell.start_build().map_err(|error| error.to_string())?;
    ask(&restoring)?;
    Ok((restoring, build))
}

/// Returns the restore that follows the first one, which Rustide has started by itself.
///
/// # Errors
///
/// Returns what did not happen.
pub(crate) fn take_next_restore(restoring: &RestoringShell) -> Result<PlayedBuild, String> {
    // The first one still counts as running until Rustide has heard of its end.
    if restoring.shell.wait_until_shown(|_| restoring.state().get("startedBy") == Some(&json!("command"))) {
        restoring.take_restore()
    } else {
        Err("no restore followed".to_owned())
    }
}

/// Opens a solution of which only `Shop.Web` was read, and has the language services load it.
///
/// # Errors
///
/// Returns what did not happen.
fn open_with_unread_projects() -> Result<RestoringShell, String> {
    let restoring = RestoringShell::new(&["Shop.Core", "Shop.Data", "Shop.Web"])?;
    restoring.write_results("Shop.Web").map_err(|error| error.to_string())?;
    restoring.start_opening()?;
    restoring.evaluate("Shop.Web");
    restoring.finish_load();
    restoring.shell.settle();
    change_references(&restoring);
    Ok(restoring)
}

/// Returns when the language services last began to load the solution.
fn load_start(restoring: &RestoringShell) -> Option<SystemTime> {
    restoring.shell.context.read(|app| restoring.shell.solution.read(app).language_load_start())
}

/// Has the open solution take in that `Shop.Web` references `Shop.Core` from now on, without asking for packages.
pub(crate) fn change_references(restoring: &RestoringShell) {
    let [web, core] = ["Shop.Web", "Shop.Core"].map(|name| restoring.project_path(name));
    restoring.shell.context.update(|app| restoring.shell.solution.update(app, |service, context| service.change_references(&web, &[core], &[], context)));
    restoring.shell.context.run_until_parked();
}

/// Covers RESTORE-045: whoever asks while a restore runs is not refused. However many ask and however that restore ends, one more follows it.
#[test]
fn restore_packages_when_asked_twice_during_a_restore_should_restore_once_afterwards() {
    for outcome in [BuildOutcome::Succeeded, BuildOutcome::Failed] {
        // Arrange
        let (restoring, mut restore) = ask_during_a_restore().expect("the call is remembered");
        ask(&restoring).expect("the second call is remembered too");
        let has_waited = restoring.starts_nothing();

        // Act
        restoring.write_all_results().expect("the files can be written");
        restore.send_response(outcome, [0; 4]).expect("the restore can end");

        // Assert
        assert!(has_waited, "{outcome:?}: two ran at once");
        let mut next = take_next_restore(&restoring).expect("a restore follows");
        assert_eq!((&restoring.state()["startedBy"], restoring.shell.status_bar()), (&json!("command"), RESTORING.to_owned()), "{outcome:?}");
        restoring.succeed(&mut next).expect("the restore ends");
        assert!(restoring.starts_nothing(), "{outcome:?}: it was restored more than once");
    }
}

/// Covers RESTORE-045: a build that runs cannot know what was changed since it began, so a restore follows it, however it ends.
#[test]
fn restore_packages_when_asked_during_a_build_should_restore_once_afterwards() {
    for outcome in [BuildOutcome::Succeeded, BuildOutcome::Failed, BuildOutcome::Cancelled] {
        // Arrange
        let (restoring, mut build) = ask_during_a_build().expect("the call is remembered");
        let has_waited = restoring.starts_nothing();

        // Act
        build.send_response(outcome, [1, 0, 0, 0]).expect("the build can end");

        // Assert
        assert!(has_waited, "{outcome:?}: it was restored beside the build");
        let mut restore = restoring.take_restore().expect("a restore follows the build");
        restoring.succeed(&mut restore).expect("the restore ends");
        assert!(restoring.starts_nothing(), "{outcome:?}: it was restored more than once");
    }
}

/// Covers RESTORE-045: once the solution has changed, the build that waits restores itself, and that is the one restore.
#[test]
fn build_solution_when_it_waits_with_a_remembered_restore_should_restore_in_its_place() {
    // Arrange
    let (restoring, mut restore) = ask_during_a_restore().expect("the call is remembered");
    change_references(&restoring);
    restoring.shell.run(BUILD_SOLUTION);

    // Act
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    let mut build = restoring.shell.take_started_build().expect("the build starts");
    assert_eq!(build.request.restore, RestoreChoice::Run);
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the build can end");
    assert_eq!(restoring.shell.wait_for_end(), "succeeded");
    assert!(restoring.starts_nothing(), "it was restored more than once");
}

/// Covers RESTORE-045: a build that was cancelled has not restored in the place of the remembered restore, which follows it.
#[test]
fn cancel_when_a_build_restores_in_the_place_of_another_should_restore_afterwards() {
    // Arrange
    let (restoring, mut restore) = ask_during_a_restore().expect("the call is remembered");
    change_references(&restoring);
    restoring.shell.run(BUILD_SOLUTION);
    restoring.succeed(&mut restore).expect("the restore ends");
    let mut build = restoring.shell.take_started_build().expect("the build starts");

    // Act
    restoring.shell.run(CANCEL);
    build.send_response(BuildOutcome::Cancelled, [0; 4]).expect("the build can end");

    // Assert
    assert_eq!(restoring.shell.wait_for_end(), "cancelled");
    assert!(restoring.take_restore().is_ok(), "nothing was restored after the build");
}

/// Covers RESTORE-045 and RESTORE-031: a build that does not restore waits for the remembered restore too, so that it has the packages.
#[test]
fn build_solution_when_it_does_not_restore_should_wait_for_a_remembered_restore() {
    // Arrange
    let (restoring, mut restore) = ask_during_a_restore().expect("the call is remembered");
    restoring.choose("packages.restore-before-build", false);
    restoring.shell.run(BUILD_SOLUTION);

    // Act
    restoring.write_all_results().expect("the files can be written");
    restore.send_response(BuildOutcome::Succeeded, [0; 4]).expect("the restore can end");

    // Assert
    let mut next = take_next_restore(&restoring).expect("a restore comes before the build");
    assert!(restoring.starts_nothing(), "the build did not wait");
    restoring.succeed(&mut next).expect("the restore ends");
    let build = restoring.shell.take_started_build().expect("the build starts");
    assert_eq!(build.request.restore, RestoreChoice::LeaveOut);
}

/// Covers RESTORE-054: a change of references during a restore counts as an added project does, also when nobody has asked for the packages.
#[test]
fn build_solution_when_references_changed_during_the_restore_should_restore_itself() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Core", "Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");
    change_references(&restoring);
    restoring.shell.run(BUILD_SOLUTION);

    // Act
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    let build = restoring.shell.take_started_build().expect("the build starts");
    assert_eq!(build.request.restore, RestoreChoice::Run);
}

/// Covers RESTORE-045: whoever cancels a restore does not want the one after it either.
#[test]
fn cancel_restore_when_another_is_remembered_should_forget_it() {
    // Arrange
    let (restoring, mut restore) = ask_during_a_restore().expect("the call is remembered");

    // Act
    restoring.shell.run(CANCEL_RESTORE);

    // Assert
    restoring.end(&mut restore, BuildOutcome::Cancelled).expect("the restore ends");
    assert!(restoring.starts_nothing(), "another restore followed the one that was cancelled");
}

/// Covers RESTORE-045 and RESTORE-021: with the solution goes what was remembered for it, whether a restore or a build ran.
#[test]
fn close_solution_when_a_restore_is_remembered_should_forget_it() {
    for (case, asked) in [("during a restore", ask_during_a_restore()), ("during a build", ask_during_a_build())] {
        // Arrange
        let (restoring, _running) = asked.expect("the call is remembered");

        // Act
        restoring.shell.close_solution();

        // Assert
        assert!(restoring.starts_nothing(), "{case}: something was restored after the solution was closed");
        restoring.write_all_results().expect("the files can be written");
        restoring.open().expect("the solution loads again");
        assert!(restoring.starts_nothing(), "{case}: what was remembered came into the next solution");
    }
}

/// Covers RESTORE-045 and EXITING-004: nothing new starts on the way out.
#[test]
fn exit_rustide_when_a_restore_is_remembered_should_start_nothing() {
    for (case, asked) in [("during a restore", ask_during_a_restore()), ("during a build", ask_during_a_build())] {
        // Arrange
        let (restoring, _running) = asked.expect("the call is remembered");

        // Act
        restoring.shell.context.update(exit_rustide);

        // Assert
        assert!(restoring.starts_nothing(), "{case}: something was started while Rustide ends");
    }
}

/// Covers RESTORE-045 and RESTORE-030: the setting counts as it is when the turn of the restore comes.
#[test]
fn restore_packages_when_switched_off_before_its_turn_should_restore_nothing() {
    // Arrange
    let (restoring, mut restore) = ask_during_a_restore().expect("the call is remembered");
    restoring.choose("packages.download-missing", false);

    // Act
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    assert!(restoring.starts_nothing(), "it was restored although that is switched off");
}

/// Covers RESTORE-045: what cannot be restored at all is refused as always, and nothing is remembered.
#[test]
fn restore_packages_when_nothing_can_be_restored_should_say_why() {
    // Arrange
    let (restoring, _restore) = ask_during_a_restore().expect("the call is remembered");
    restoring.choose("packages.download-missing", false);

    // Act
    let switched_off = ask(&restoring);
    restoring.shell.close_solution();
    restoring.choose("packages.download-missing", true);
    let without_a_solution = ask(&restoring);

    // Assert
    assert!(switched_off.is_err_and(|reason| reason.contains("switched off")));
    assert!(without_a_solution.is_err_and(|reason| reason.contains("no solution")));
}

/// Covers RESTORE-054 and RESTORE-044: packages came, by a restore or by a build, for projects that nobody had read yet. Once they are read, the language
/// services load the solution again, and wait a moment before, so that one load serves projects that are read shortly after one another.
#[test]
fn restore_when_projects_are_read_after_their_packages_came_should_load_them_together() {
    for command in [RESTORE, BUILD_SOLUTION] {
        // Arrange
        let restoring = open_with_unread_projects().expect("the solution loads");
        restoring.shell.run(command);
        let mut running = restoring.shell.take_started_build().expect("it starts");
        for name in ["Shop.Core", "Shop.Data"] {
            restoring.write_results(name).expect("the files can be written");
        }
        running.send_response(BuildOutcome::Succeeded, [0; 4]).expect("it can end");
        restoring.shell.settle();
        let before = load_start(&restoring);

        // Act
        restoring.evaluate("Shop.Core");
        restoring.shell.context.run_until_parked();
        let after_the_first = load_start(&restoring);
        restoring.evaluate("Shop.Data");
        restoring.shell.settle();

        // Assert
        let after_both = load_start(&restoring);
        assert!(before.is_some(), "{command}: nothing was loaded at first");
        assert_eq!(after_the_first, before, "{command}: it did not wait for the other one");
        assert!(after_both > before, "{command}: the packages stay unknown");
        restoring.shell.settle();
        assert_eq!(load_start(&restoring), after_both, "{command}: it was loaded more than once");
    }
}

/// Covers RESTORE-054: a project that was read late, and whose packages were there before the language services loaded the solution, loads nothing again.
#[test]
fn restore_when_a_project_is_read_later_and_nothing_came_should_not_load_again() {
    // Arrange
    let restoring = open_with_unread_projects().expect("the solution loads");
    restoring.write_all_results().expect("the files can be written");
    change_references(&restoring);
    restoring.shell.run(RESTORE);
    let mut restore = restoring.take_restore().expect("the packages are restored");
    restoring.end(&mut restore, BuildOutcome::Succeeded).expect("the restore ends");
    let before = load_start(&restoring);

    // Act
    restoring.evaluate("Shop.Core");
    restoring.shell.settle();

    // Assert
    assert_eq!(load_start(&restoring), before);
}

/// Covers RESTORE-054: an agent's build does not take the place of what a person has asked for. That runs first, as the person's, and the build restores
/// itself only when that brought nothing.
#[test]
fn build_solution_when_an_agent_builds_should_let_the_restore_of_a_person_go_first() {
    let cases = [(BuildOutcome::Succeeded, RestoreChoice::LeaveOut), (BuildOutcome::Failed, RestoreChoice::Run), (BuildOutcome::Cancelled, RestoreChoice::Run)];
    for (outcome, expected) in cases {
        // Arrange
        let (restoring, mut restore) = ask_during_a_restore().expect("the call is remembered");
        change_references(&restoring);
        run_as_agent(&restoring, &[RUN_PROGRAMS.name], |app| run_command(app, BUILD_SOLUTION)).expect("the build waits");

        // Act
        restoring.write_all_results().expect("the files can be written");
        restore.send_response(BuildOutcome::Succeeded, [0; 4]).expect("the restore can end");

        // Assert
        let mut next = take_next_restore(&restoring).expect("the person's restore comes before the build");
        assert!(restoring.starts_nothing(), "{outcome:?}: the build did not wait");
        if outcome == BuildOutcome::Cancelled {
            restoring.shell.run(CANCEL_RESTORE);
        }
        next.send_response(outcome, [0; 4]).expect("the restore can end");
        restoring.shell.settle();
        let mut build = restoring.shell.take_started_build().expect("the build starts");
        assert_eq!(build.request.restore, expected, "{outcome:?}");
        build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the build can end");
        assert_eq!(restoring.shell.wait_for_end(), "succeeded", "{outcome:?}");
        assert!(restoring.starts_nothing(), "{outcome:?}: something else followed");
    }
}

/// Covers RESTORE-045 and RESTORE-054: what an agent wrote keeps the person's restore from going first, so the build of an agent that may restores itself. When
/// that is cancelled, the person's is still there, and waits for the person.
#[test]
fn cancel_when_an_agent_builds_what_an_agent_wrote_should_leave_the_restore_of_a_person_waiting() {
    // Arrange
    let (restoring, mut restore) = ask_during_a_restore().expect("the call is remembered");
    change_references(&restoring);
    write_as_agent(&restoring);
    run_as_agent(&restoring, &[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name], |app| run_command(app, BUILD_SOLUTION)).expect("the build waits");
    restoring.succeed(&mut restore).expect("the restore ends");
    let mut build = restoring.shell.take_started_build().expect("the build starts");

    // Act
    restoring.shell.run(CANCEL);
    build.send_response(BuildOutcome::Cancelled, [0; 4]).expect("the build can end");

    // Assert
    assert_eq!((build.request.restore, restoring.shell.wait_for_end()), (RestoreChoice::Run, "cancelled".to_owned()));
    assert!(restoring.starts_nothing(), "what an agent wrote was restored for the person");
    let said = restoring.shell.status_bar();
    assert!(said.starts_with(WAITING), "the person's restore is forgotten: {said}");
}
