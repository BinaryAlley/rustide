//! Tests for what the build commands return to whoever runs them: the number of the build they started, or why they did not.

use rustide_commands::CommandOutcome;
use rustide_host_protocol::BuildOutcome;
use serde_json::json;

use crate::build_shell::{BUILD_SOLUTION, BuildShell};

/// Covers BUILDBASE-051: the result says that the build has started, not how it ended, and has its number, which grows.
#[test]
fn build_solution_when_run_should_return_the_number_of_the_build_it_started() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    for number in 1..=3 {
        // Act
        let outcome = shell.run(BUILD_SOLUTION);

        // Assert
        assert_eq!(outcome, CommandOutcome::Started { operation: number });
        shell.take_started_build().expect("the build started").send_response(BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
        assert_eq!(shell.wait_for_end(), "succeeded");
        assert_eq!(shell.current()["number"], json!(number));
    }
}

/// Covers BUILD-030: a second build is refused with the number of the running one, without a message, and nothing is queued.
#[test]
fn build_solution_when_a_build_runs_should_fail_and_name_it() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    shell.start_build().expect("the build starts").send_response(BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
    shell.wait_for_end();
    let mut running = shell.start_build().expect("the next build starts");
    let status = shell.status_bar();

    // Act
    let is_enabled = shell.is_enabled(BUILD_SOLUTION);
    let outcome = shell.run(BUILD_SOLUTION);

    // Assert
    assert!(!is_enabled);
    let CommandOutcome::Failed { message } = outcome else { panic!("unexpected outcome: {outcome:?}") };
    assert!(message.contains('2'), "the message does not name the running build: {message}");
    assert_eq!(shell.status_bar(), status);
    running.send_response(BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
    assert_eq!(shell.wait_for_end(), "succeeded");
    shell.context.run_until_parked();
    assert!(shell.host.try_next_start().is_none(), "the refused build was started later");
    assert_eq!(shell.current()["number"], json!(2));
}
