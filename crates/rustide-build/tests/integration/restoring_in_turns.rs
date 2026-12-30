//! Behavior tests for changes of packages, which take turns with builds and restores (NUGET-055, NUGET-058 and NUGET-067 in specs/packages/nuget-window.md).

use async_channel::Receiver;
use rustide_commands::CommandOrigin;
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{ClosedFolder, ClosedFolders, PackageRestoreEnd, PackageTurn, RUN_PROGRAMS, SolutionService, package_turns};
use serde_json::json;

use crate::{
    build_shell::{BUILD_SOLUTION, PlayedBuild},
    restoring_for_agents::{allow, write_as_agent},
    restoring_later::{ask, take_next_restore},
    restoring_shell::{CANCEL_RESTORE, RESTORE, RestoringShell},
};

/// Whether a restore has ended as it should.
type EndCheck = fn(&PackageRestoreEnd) -> bool;

/// Opens a solution whose packages are there, so that nothing is restored by itself.
///
/// # Errors
///
/// Returns what did not happen.
fn open_restored() -> Result<RestoringShell, String> {
    let restoring = RestoringShell::new(&["Shop.Web"])?;
    restoring.write_all_results().map_err(|error| error.to_string())?;
    restoring.open()?;
    restoring.shell.settle();
    Ok(restoring)
}

/// Puts a change of packages into the queue.
///
/// # Panics
///
/// Panics when the build feature gives no turns, which makes the test fail.
#[expect(clippy::expect_used, reason = "without turns there is nothing to test")]
fn wait_for_turn(restoring: &RestoringShell) -> Receiver<PackageTurn> {
    let turn = restoring.shell.context.update(|app| package_turns(app).expect("the build feature gives turns").take_turn(app));
    restoring.shell.context.run_until_parked();
    turn
}

/// Restores within the turn, on behalf of `origin`.
///
/// # Errors
///
/// Returns why that was refused.
fn restore_in_turn(restoring: &RestoringShell, origin: CommandOrigin) -> Result<Receiver<PackageRestoreEnd>, String> {
    let end = restoring.shell.context.update(|app| package_turns(app).ok_or_else(|| "the build feature gives no turns".to_owned())?.restore(origin, app));
    restoring.shell.context.run_until_parked();
    end
}

/// Covers NUGET-058: a second change waits until the first one is done.
#[test]
fn take_turn_when_another_change_runs_should_wait_until_that_ends() {
    // Arrange
    let restoring = open_restored().expect("the solution opens");
    let first = wait_for_turn(&restoring).try_recv().expect("nothing else runs");
    let second = wait_for_turn(&restoring);
    let has_waited = second.is_empty();

    // Act
    drop(first);
    restoring.shell.context.run_until_parked();

    // Assert
    assert!(has_waited, "two changes ran at once");
    assert!(second.try_recv().is_ok(), "the second change never begins");
}

/// Covers NUGET-058: a change waits for a restore and for a build.
#[test]
fn take_turn_when_something_runs_should_wait_until_that_ends() {
    // Arrange
    let restoring = open_restored().expect("the solution opens");
    let mut build = restoring.shell.start_build().expect("the build starts");
    let turn = wait_for_turn(&restoring);
    let has_waited = turn.is_empty();

    // Act
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the build can end");

    // Assert
    assert!(has_waited, "the change ran beside the build");
    assert!(restoring.shell.wait_until_shown(|_| !turn.is_empty()), "the change never begins");
}

/// Covers NUGET-058 and RESTORE-020: a build that is started during a change waits for its end.
#[test]
fn build_when_packages_are_being_changed_should_wait_until_that_ends() {
    // Arrange
    let restoring = open_restored().expect("the solution opens");
    let turn = wait_for_turn(&restoring).try_recv().expect("nothing else runs");
    restoring.shell.run(BUILD_SOLUTION);
    let has_waited = restoring.starts_nothing();

    // Act
    drop(turn);
    restoring.shell.context.run_until_parked();

    // Assert
    assert!(has_waited, "the build ran beside the change");
    assert!(restoring.shell.take_started_build().is_ok(), "the build never begins");
}

/// Covers NUGET-058: between the steps of a change nothing else restores. Whoever asks is remembered (RESTORE-045).
#[test]
fn restore_packages_when_packages_are_being_changed_should_restore_afterwards() {
    // Arrange
    let restoring = open_restored().expect("the solution opens");
    let turn = wait_for_turn(&restoring).try_recv().expect("nothing else runs");
    ask(&restoring).expect("the call is remembered");
    let has_waited = restoring.starts_nothing();

    // Act
    drop(turn);

    // Assert
    assert!(has_waited, "it was restored between the steps");
    assert!(take_next_restore(&restoring).is_ok(), "no restore follows");
}

/// Covers NUGET-055: whoever changes packages hears how its restore ended.
#[test]
fn restore_when_it_ends_should_tell_how() {
    let ends: [(BuildOutcome, EndCheck); 2] =
        [(BuildOutcome::Succeeded, |end| *end == PackageRestoreEnd::Succeeded), (BuildOutcome::Failed, |end| matches!(end, PackageRestoreEnd::Failed { .. }))];
    for (outcome, is_expected) in ends {
        // Arrange
        let restoring = open_restored().expect("the solution opens");
        let _turn = wait_for_turn(&restoring).try_recv().expect("nothing else runs");
        let end = restore_in_turn(&restoring, CommandOrigin::User).expect("a person may restore");
        let mut restore: PlayedBuild = restoring.take_restore().expect("the restore starts");

        // Act
        restoring.end(&mut restore, outcome).expect("the restore ends");

        // Assert
        let told = end.try_recv().expect("the end is told");
        assert!(is_expected(&told), "{outcome:?}: {told:?}");
    }
}

/// Covers NUGET-056.
#[test]
fn restore_when_it_is_cancelled_should_tell_so() {
    // Arrange
    let restoring = open_restored().expect("the solution opens");
    let _turn = wait_for_turn(&restoring).try_recv().expect("nothing else runs");
    let end = restore_in_turn(&restoring, CommandOrigin::User).expect("a person may restore");
    let mut restore = restoring.take_restore().expect("the restore starts");

    // Act
    restoring.shell.run(CANCEL_RESTORE);
    restoring.end(&mut restore, BuildOutcome::Cancelled).expect("the restore ends");

    // Assert
    assert_eq!(end.try_recv(), Ok(PackageRestoreEnd::Cancelled));
}

/// Covers NUGET-058: a closed solution takes everybody's turn away.
#[test]
fn take_turn_when_the_solution_is_closed_should_let_everybody_go() {
    // Arrange
    let restoring = open_restored().expect("the solution opens");
    let _turn = wait_for_turn(&restoring).try_recv().expect("nothing else runs");
    let waiting = wait_for_turn(&restoring);
    let end = restore_in_turn(&restoring, CommandOrigin::User).expect("a person may restore");

    // Act
    restoring.shell.context.update(|app| restoring.shell.solution.update(app, SolutionService::close));
    restoring.shell.context.run_until_parked();

    // Assert
    assert!(waiting.is_closed(), "a change waits for a closed solution");
    assert!(end.is_closed(), "a restore of a closed solution is waited for");
}

/// Covers NUGET-067 and RESTORE-048: an agent that lacks Run Programs, or that has written meanwhile, restores nothing.
#[test]
fn restore_when_an_agent_lacks_a_permission_should_be_refused() {
    // Arrange
    let restoring = open_restored().expect("the solution opens");
    allow(&restoring, &[]);
    let _turn = wait_for_turn(&restoring).try_recv().expect("nothing else runs");

    // Act
    let refused = restore_in_turn(&restoring, CommandOrigin::Agent(None));

    // Assert
    assert!(refused.is_err_and(|refusal| refusal.contains("Run Programs")));
    assert_eq!(restoring.state()["isRunning"], json!(false));
}

/// Covers NUGET-055 and RESTORE-045: what an agent has written while a person's change ran is not restored with it.
#[test]
fn restore_when_an_agent_has_written_meanwhile_should_wait_for_a_person() {
    // Arrange
    let restoring = open_restored().expect("the solution opens");
    let _turn = wait_for_turn(&restoring).try_recv().expect("nothing else runs");
    write_as_agent(&restoring);

    // Act
    let refused = restore_in_turn(&restoring, CommandOrigin::User);

    // Assert
    assert!(refused.is_err(), "it was restored without anybody asking");
}

/// Covers NUGET-058: the command says why it cannot run.
#[test]
fn restore_command_when_packages_are_being_changed_should_be_disabled() {
    // Arrange
    let restoring = open_restored().expect("the solution opens");
    let is_enabled = || restoring.shell.is_enabled(RESTORE);
    let was_enabled = is_enabled();

    // Act
    let turn = wait_for_turn(&restoring).try_recv().expect("nothing else runs");
    let is_enabled_meanwhile = is_enabled();
    drop(turn);
    restoring.shell.context.run_until_parked();

    // Assert
    assert_eq!((was_enabled, is_enabled_meanwhile, is_enabled()), (true, false, true));
}

/// Covers NUGET-100: the restore after a change of an agent leaves out a project that the agent may not use, and one for a person restores everything.
#[test]
fn restore_when_an_agent_may_not_use_every_project_should_name_the_others() {
    for (origin, expected) in [(CommandOrigin::Agent(None), Some("Shop.Web")), (CommandOrigin::User, None)] {
        // Arrange
        let restoring = RestoringShell::new(&["Shop.Core", "Shop.Web"]).expect("the shell starts");
        restoring.write_all_results().expect("the results can be written");
        restoring.open().expect("the solution opens");
        restoring.shell.settle();
        allow(&restoring, &[RUN_PROGRAMS.name]);
        let closed = ClosedFolder::new(restoring.shell.path_of("Shop.Core"), "This did not run. The folder is closed.");
        restoring.shell.context.update(|app| ClosedFolders::close(app, closed));
        let _turn = wait_for_turn(&restoring).try_recv().expect("nothing else runs");

        // Act
        let end = restore_in_turn(&restoring, origin);
        let restore = restoring.take_restore().expect("the restore starts");

        // Assert
        assert!(end.is_ok(), "{origin:?}");
        let expected = expected.map(|name| vec![restoring.project_path(name).to_string_lossy().into_owned()]);
        assert_eq!(restore.request.project_paths, expected, "{origin:?}");
    }
}
