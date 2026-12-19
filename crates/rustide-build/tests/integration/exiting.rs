//! Integration tests for the end of a build when Rustide exits (BUILD-043, EXITING-011): the one way out waits for it, with the build's own limit.

use std::time::Duration;

use rustide_build::BuildOptions;
use rustide_host_protocol::{BuildOutcome, MessageToHost};
use rustide_user_interface::{ExitProgress, exit_progress, exit_rustide, exit_works};
use rustide_workspace::fixtures::FakeLanguageHost;
use serde_json::json;

use crate::build_shell::{BUILD_SOLUTION, BuildShell, PlayedBuild};

/// How long the builds of these tests may take to end, so long that waiting for a message of the host never uses it up.
const LIMIT: Duration = Duration::from_secs(4);

/// Returns the shell with an open solution whose builds have [`LIMIT`] to end.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_limit() -> Result<BuildShell, String> {
    let host = FakeLanguageHost::default();
    let options = BuildOptions::with_connection(host.connector()).with_cancel_limit(LIMIT);
    let shell = BuildShell::with_options(host, options, "<Solution />")?;
    shell.open_solution()?;
    Ok(shell)
}

/// Starts a build that says that it runs.
///
/// # Errors
///
/// Returns what did not happen.
fn running_build(shell: &BuildShell) -> Result<PlayedBuild, String> {
    let mut build = shell.start_build().map_err(|error| error.to_string())?;
    build.send_started(1).map_err(|error| error.to_string())?;
    if shell.wait_until(|waiting| !waiting.lines().is_empty()) { Ok(build) } else { Err("the build did not say that it runs".to_owned()) }
}

/// Exits Rustide and lets what that starts settle. No time passes.
fn exit(shell: &BuildShell) {
    shell.context.update(exit_rustide);
    shell.context.run_until_parked();
}

/// Returns how far exiting is.
fn progress(shell: &BuildShell) -> ExitProgress {
    shell.context.read(exit_progress)
}

/// Returns whether `message` asks the host to cancel the build.
const fn is_cancellation(message: &MessageToHost) -> bool {
    matches!(message, MessageToHost::CancelRequestNotification(_))
}

/// Covers EXITING-011: ending a build by force takes a moment after its limit, so the feature may take longer than that, but not longer than any may.
#[test]
fn register_build_when_called_should_register_what_it_finishes_with_more_time_than_a_build_gets() {
    // Arrange
    let host = FakeLanguageHost::default();
    let options = BuildOptions::with_connection(host.connector());
    let shell = BuildShell::with_options(host, options, "<Solution />").expect("the shell can be set up");

    // Act
    let works = shell.context.read(exit_works);

    // Assert
    let limit = works.iter().find(|(name, _)| *name == "Build").map(|(_, limit)| *limit).expect("the build feature registers what it finishes");
    assert!(limit > Duration::from_secs(5) && limit <= Duration::from_secs(10), "{limit:?}");
}

/// Covers EXITING-004.
#[test]
fn exit_rustide_when_no_build_runs_should_end_without_a_pause() {
    for has_built in [false, true] {
        // Arrange
        let shell = shell_with_limit().expect("the shell can be set up");
        if has_built {
            let mut build = running_build(&shell).expect("the build starts");
            build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
            assert_eq!(shell.wait_for_end(), "succeeded");
        }

        // Act
        exit(&shell);

        // Assert
        assert_eq!(progress(&shell), ExitProgress::Ended, "has built: {has_built}");
    }
}

/// Covers BUILD-043: the build is asked to stop, and Rustide ends as soon as it has.
#[test]
fn exit_rustide_when_a_build_runs_should_cancel_it_and_end_when_it_has_ended() {
    // Arrange
    let shell = shell_with_limit().expect("the shell can be set up");
    let mut build = running_build(&shell).expect("the build starts");
    let exits_at = shell.context.executor().now();

    // Act
    exit(&shell);

    // Assert
    assert!(build.process.receive_until(is_cancellation).is_some(), "the host was not asked to stop");
    assert_eq!(progress(&shell), ExitProgress::Finishing, "the build has not ended yet");
    build.send_response(BuildOutcome::Cancelled, [0, 0, 0, 1]).expect("the process still runs and is listened to");
    assert!(shell.wait_until(|waiting| progress(waiting) == ExitProgress::Ended));
    assert!(shell.context.executor().now().duration_since(exits_at) < LIMIT, "it did not wait for the limit");
    assert!(build.process.wait_until_closed(), "the process is still there");
    assert_eq!(shell.state("build.status")["isRunning"], json!(false));
}

/// Covers BUILD-041 and BUILD-043: what has not ended after the build's own limit is ended by force, and Rustide ends then.
#[test]
fn exit_rustide_when_the_build_does_not_react_should_end_it_by_force_after_its_own_limit() {
    // Arrange
    let shell = shell_with_limit().expect("the shell can be set up");
    let mut build = running_build(&shell).expect("the build starts");
    let moment = Duration::from_millis(1);

    // Act
    exit(&shell);
    shell.context.executor().advance_clock(LIMIT.saturating_sub(moment));
    shell.context.run_until_parked();
    let before_the_limit = (progress(&shell), build.send_project_started(1, "Late").is_ok());
    shell.context.executor().advance_clock(moment);

    // Assert
    assert_eq!(before_the_limit, (ExitProgress::Finishing, true), "nothing is ended by force before the limit");
    assert!(shell.wait_until(|waiting| progress(waiting) == ExitProgress::Ended));
    assert!(build.process.receive_until(is_cancellation).is_some(), "the host was not asked to stop first");
    assert!(build.process.wait_until_closed(), "the process is still there");
}

/// Covers BUILD-043: a build that is being cancelled already, by hand or with its solution, is waited for, and gets no more time by that.
#[test]
fn exit_rustide_when_the_build_is_being_cancelled_already_should_wait_for_it_only_until_its_first_limit() {
    for closes_solution in [false, true] {
        // Arrange
        let shell = shell_with_limit().expect("the shell can be set up");
        let mut build = running_build(&shell).expect("the build starts");
        if closes_solution {
            shell.close_solution();
        } else {
            shell.run("build.cancel");
        }
        shell.context.executor().advance_clock(LIMIT.saturating_sub(Duration::from_secs(1)));
        shell.context.run_until_parked();

        // Act
        exit(&shell);
        let at_once = progress(&shell);
        shell.context.executor().advance_clock(Duration::from_secs(1));

        // Assert
        assert_eq!(at_once, ExitProgress::Finishing, "closes the solution: {closes_solution}");
        let ended_at = shell.context.executor().now();
        assert!(shell.wait_until(|waiting| progress(waiting) == ExitProgress::Ended));
        assert!(build.process.wait_until_closed(), "closes the solution: {closes_solution}: the process is still there");
        assert!(shell.context.executor().now().duration_since(ended_at) < LIMIT, "closes the solution: {closes_solution}: it got a limit of its own again");
    }
}

/// Covers BUILD-043 and EXITING-003: a build whose files are still being saved never starts, and the files are written.
#[test]
fn exit_rustide_when_the_files_for_a_build_are_being_saved_should_save_them_and_start_no_process() {
    // Arrange
    let shell = shell_with_limit().expect("the shell can be set up");
    let (_path, outcomes) = shell.open_changed_document("Customer.cs");
    shell.run(BUILD_SOLUTION);

    // Act
    exit(&shell);
    let while_saving = progress(&shell);
    outcomes.try_send(Ok(())).expect("the document is being saved");

    // Assert
    assert_ne!(while_saving, ExitProgress::Ended, "the file is not written yet");
    assert!(shell.wait_until(|waiting| progress(waiting) == ExitProgress::Ended));
    assert_eq!(shell.is_dirty(), Some(false));
    let current = shell.current();
    assert_eq!(current["state"], json!("cancelled"), "{current}");
    assert!(shell.host.try_next_start().is_none(), "a process was started although Rustide was exiting");
}
