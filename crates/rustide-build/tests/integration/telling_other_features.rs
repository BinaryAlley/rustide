//! Behavior tests for what building tells the other features, and for a feature that holds builds off (TESTEXP-010, TESTEXP-032 and TESTEXP-035 of
//! specs/test/test-explorer.md, as far as they are about building).

use gpui::{AppContext as _, Entity, Subscription};
use rustide_commands::CommandOutcome;
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{SolutionBuildEvent, SolutionBuilds};
use serde_json::json;

use crate::build_shell::{BUILD_SOLUTION, BuildShell};

/// Keeps what it is told about builds.
struct Listener {
    /// What it was told, in that order.
    heard: Vec<SolutionBuildEvent>,
    /// Keeps it listening.
    _subscription: Subscription,
}

impl Listener {
    /// Creates a listener that listens from now on.
    fn new(shell: &BuildShell) -> Entity<Self> {
        shell.context.update(|app| {
            let builds = SolutionBuilds::global(app);
            app.new(|listener_context| {
                let subscription = listener_context.subscribe(&builds, |listener: &mut Self, _, event: &SolutionBuildEvent, _| listener.heard.push(*event));
                Self { heard: Vec::new(), _subscription: subscription }
            })
        })
    }

    /// Returns what `listener` was told so far.
    fn heard(listener: &Entity<Self>, shell: &BuildShell) -> Vec<SolutionBuildEvent> {
        listener.read_with(&shell.context, |listening, _| listening.heard.clone())
    }
}

/// Covers TESTEXP-010 and TESTEXP-032: a feature that follows builds hears when one starts, and how it ended, with the number that the command returned.
#[test]
fn build_solution_when_builds_end_should_tell_the_other_features_how() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let listener = Listener::new(&shell);
    let cases = [(BuildOutcome::Succeeded, [1, 0, 0, 0], true), (BuildOutcome::Failed, [0, 1, 0, 0], false), (BuildOutcome::Cancelled, [0, 0, 0, 1], false)];

    for (number, (outcome, counts, has_succeeded)) in (1_u64..).zip(cases) {
        // Act
        let started = shell.run(BUILD_SOLUTION);
        let heard_while_running = Listener::heard(&listener, &shell);
        let mut build = shell.take_started_build().expect("the build starts");
        build.send_started(1).expect("the engine reads");
        build.send_response(outcome, counts).expect("the engine reads");
        shell.wait_for_end();
        shell.settle();

        // Assert
        assert_eq!(started, CommandOutcome::Started { operation: number });
        assert_eq!(heard_while_running.last(), Some(&SolutionBuildEvent::Started { number }), "build {number}");
        let heard = Listener::heard(&listener, &shell);
        assert_eq!(heard.last(), Some(&SolutionBuildEvent::Ended { number, has_succeeded }), "build {number}");
        assert_eq!(heard.len(), usize::try_from(number).expect("a small number") * 2, "each build is told of twice: {heard:?}");
    }
}

/// Covers TESTEXP-032: a build that could not begin has ended too, without success, so that nobody waits for it.
#[test]
fn build_solution_when_a_file_cannot_be_saved_should_tell_that_the_build_ended_without_success() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let listener = Listener::new(&shell);
    let (_path, saved) = shell.open_changed_document("Customer.cs");

    // Act
    shell.run(BUILD_SOLUTION);
    saved.try_send(Err("the disk is full".to_owned())).expect("the document waits");
    let has_ended = shell.wait_until(|waiting| waiting.state("build.status")["isRunning"] == json!(false));
    shell.settle();

    // Assert
    assert!(has_ended);
    let expected = [SolutionBuildEvent::Started { number: 1 }, SolutionBuildEvent::Ended { number: 1, has_succeeded: false }];
    assert_eq!(Listener::heard(&listener, &shell), expected);
}

/// Covers TESTEXP-035: while a feature that uses the built files holds builds off, the command is disabled, says why when it is run, and starts nothing.
#[test]
fn build_solution_when_a_feature_holds_builds_off_should_be_disabled_and_say_why() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let listener = Listener::new(&shell);
    let status_before = shell.state("build.status");
    shell.context.update(|app| SolutionBuilds::hold(app, "tests", "Tests are running."));

    // Act
    let (is_enabled_while_held, outcome) = (shell.is_enabled(BUILD_SOLUTION), shell.run(BUILD_SOLUTION));
    shell.settle();
    let (status_while_held, started_while_held) = (shell.state("build.status"), shell.host.try_next_start().is_some());
    shell.context.update(|app| SolutionBuilds::release(app, "tests"));
    let (is_enabled_afterwards, outcome_afterwards) = (shell.is_enabled(BUILD_SOLUTION), shell.run(BUILD_SOLUTION));

    // Assert
    assert!(!is_enabled_while_held);
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Tests are running.")), "unexpected outcome: {outcome:?}");
    assert_eq!(status_while_held, status_before);
    assert!(!started_while_held, "a process was started");
    assert!(is_enabled_afterwards);
    assert_eq!(outcome_afterwards, CommandOutcome::Started { operation: 1 });
    assert_eq!(Listener::heard(&listener, &shell), [SolutionBuildEvent::Started { number: 1 }]);
}
