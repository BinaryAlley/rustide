//! Behavior tests for what building tells the other features, and for a feature that holds builds off (TESTEXP-010, TESTEXP-032 and TESTEXP-035 of
//! specs/test/test-explorer.md, as far as they are about building).

use std::{path::PathBuf, sync::Arc};

use gpui::{AppContext as _, Entity, Subscription};
use rustide_commands::CommandOutcome;
use rustide_host_protocol::{BuildOutcome, ProjectBuildOutcome, SkipReason};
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
                let subscription =
                    listener_context.subscribe(&builds, |listener: &mut Self, _, event: &SolutionBuildEvent, _| listener.heard.push(event.clone()));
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
        assert_eq!(heard.last(), Some(&SolutionBuildEvent::Ended { number, has_succeeded, rebuilt_project_paths: Arc::default() }), "build {number}");
        assert_eq!(heard.len(), usize::try_from(number).expect("a small number") * 2, "each build is told of twice: {heard:?}");
    }
}

/// Returns the projects that the last build which `listener` heard the end of built again, sorted, or `None` when it heard of no end.
fn rebuilt_projects(listener: &Entity<Listener>, shell: &BuildShell) -> Option<Vec<PathBuf>> {
    let ended = Listener::heard(listener, shell).into_iter().rev().find_map(|event| match event {
        SolutionBuildEvent::Started { .. } => None,
        SolutionBuildEvent::Ended { rebuilt_project_paths, .. } => Some(rebuilt_project_paths),
    })?;
    let mut paths = ended.to_vec();
    paths.sort();
    Some(paths)
}

/// Covers TESTEXP-025: a build that has ended names the projects that it built again, which are those that it built with success. It names none that it
/// left as up to date, skipped or failed on, and none that was still being built when the build ended. That holds for a build that failed or was cancelled
/// later on as well.
#[test]
fn build_solution_when_a_build_has_ended_should_name_the_projects_that_it_built_again() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let listener = Listener::new(&shell);

    for (outcome, state) in [(BuildOutcome::Failed, "failed"), (BuildOutcome::Cancelled, "cancelled")] {
        let mut build = shell.start_build().expect("the build starts");
        let mut expected = vec![PathBuf::from(build.project(1, "Shop.Core").path), PathBuf::from(build.project(5, "Shop.Tests").path)];
        expected.sort();

        // Act
        build.send_started(6).expect("the engine reads");
        build.send_project_started(1, "Shop.Core").expect("the engine reads");
        build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Succeeded).expect("the engine reads");
        build.send_project_finished(2, "Shop.Web", ProjectBuildOutcome::UpToDate).expect("the engine reads");
        build.send_project_started(3, "Shop.Old").expect("the engine reads");
        build.send_project_finished(3, "Shop.Old", ProjectBuildOutcome::Failed).expect("the engine reads");
        build.send_project_finished(4, "Shop.Mail", ProjectBuildOutcome::Skipped { reason: SkipReason::NotInConfiguration }).expect("the engine reads");
        build.send_project_started(5, "Shop.Tests").expect("the engine reads");
        build.send_project_finished(5, "Shop.Tests", ProjectBuildOutcome::Succeeded).expect("the engine reads");
        build.send_project_started(6, "Shop.Late").expect("the engine reads");
        build.send_response(outcome, [2, 2, 1, 1]).expect("the engine reads");
        let ended_as = shell.wait_for_end();
        shell.settle();

        // Assert
        assert_eq!(ended_as, state);
        assert_eq!(rebuilt_projects(&listener, &shell), Some(expected), "a build that {state}");
    }
}

/// Covers TESTEXP-025: a build that had nothing to do, or that could not begin, names no project, however it ended.
#[test]
fn build_solution_when_a_build_built_nothing_again_should_name_no_project() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let listener = Listener::new(&shell);
    let mut build = shell.start_build().expect("the build starts");

    // Act
    build.send_started(2).expect("the engine reads");
    build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::UpToDate).expect("the engine reads");
    build.send_project_finished(2, "Shop.Tests", ProjectBuildOutcome::UpToDate).expect("the engine reads");
    build.send_response(BuildOutcome::Succeeded, [0, 0, 2, 0]).expect("the engine reads");
    let ended_as = shell.wait_for_end();
    shell.settle();

    // Assert
    assert_eq!(ended_as, "succeeded");
    assert_eq!(rebuilt_projects(&listener, &shell), Some(Vec::new()));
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
    let expected =
        [SolutionBuildEvent::Started { number: 1 }, SolutionBuildEvent::Ended { number: 1, has_succeeded: false, rebuilt_project_paths: Arc::default() }];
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

/// Covers COVERAGE-011: a build that is started while a feature lets builds wait is not refused, starts no process, says why in the status bar, and goes on by
/// itself afterwards.
#[test]
fn build_solution_when_a_feature_lets_builds_wait_should_go_on_when_that_is_done() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    shell.context.update(|app| SolutionBuilds::delay(app, "coverage", "Files are being put back."));

    // Act
    let (is_enabled, outcome) = (shell.is_enabled(BUILD_SOLUTION), shell.run(BUILD_SOLUTION));
    shell.settle();
    let (is_running, has_started) = (shell.state("build.status")["isRunning"].clone(), shell.host.try_next_start().is_some());
    let text = shell.status_bar();
    shell.context.update(|app| SolutionBuilds::end_delay(app, "coverage"));
    let mut build = shell.take_started_build().expect("the build goes on");
    build.send_started(1).expect("the engine reads");
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");

    // Assert
    assert!(is_enabled);
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert_eq!((is_running, has_started), (json!(true), false));
    assert_eq!(text, "Files are being put back.");
    assert_eq!(shell.wait_for_end(), "succeeded");
}

/// Covers COVERAGE-011: a build that waits for a feature can be cancelled, and does not start when that is done.
#[test]
fn cancel_when_the_build_waits_for_a_feature_should_end_it_for_good() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    shell.context.update(|app| SolutionBuilds::delay(app, "coverage", "Files are being put back."));
    shell.run(BUILD_SOLUTION);
    shell.settle();

    // Act
    let cancelled = shell.run("build.cancel");
    let ended_as = shell.wait_for_end();
    shell.context.update(|app| SolutionBuilds::end_delay(app, "coverage"));
    shell.settle();

    // Assert
    assert_eq!((cancelled, ended_as.as_str()), (CommandOutcome::Completed, "cancelled"));
    assert!(shell.host.try_next_start().is_none(), "a process was started");
}

/// Covers BUILD-076: a clean is told as a build is, and names no project as built again, since it made nothing new. A rebuild and a pack name theirs.
#[test]
fn clean_solution_when_it_has_ended_should_name_no_project_as_built_again() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let listener = Listener::new(&shell);

    for (id, is_built) in [("build.clean-solution", false), ("build.rebuild-solution", true)] {
        // Act
        shell.run(id);
        let mut build = shell.take_started_build().expect("the build starts");
        build.send_started(1).expect("the engine reads");
        build.send_project_started(1, "Shop.Core").expect("the engine reads");
        build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Succeeded).expect("the engine reads");
        build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
        let ended_as = shell.wait_for_end();
        shell.settle();

        // Assert
        assert_eq!(ended_as, "succeeded", "{id}");
        let expected: Vec<PathBuf> = is_built.then(|| PathBuf::from(build.project(1, "Shop.Core").path)).into_iter().collect();
        assert_eq!(rebuilt_projects(&listener, &shell), Some(expected), "{id}");
    }
}
