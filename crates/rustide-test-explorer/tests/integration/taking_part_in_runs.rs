//! Integration tests for features that take part in a run of tests through [`TestRuns`]: TESTEXP-100. A feature of the test's own stands for them.

use std::{cell::RefCell, rc::Rc};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, Task};
use rustide_host_protocol::{
    MessageFromHost, MessageToHost, TestCollector, TestOutcome, TestOutput, TestOutputSeverity, TestRequestOutcome, TestsCollectedNotification,
};
use rustide_user_interface::{SolutionBuildEvent, TestRunEnd, TestRunEnding, TestRunParticipant, TestRunPlan, TestRuns};
use serde_json::json;

use crate::{
    running_tests::{has_ended, play_run, shell_with_found_tests},
    test_explorer_shell::{PROJECT, RUN_STATE, TestExplorerShell},
    test_host::{FRAMEWORK, REQUEST, result_of, results, run_ended, run_started, test_named},
};

/// Runs all tests.
const RUN_ALL: &str = "test.run-all";

/// What a feature that takes part was told, and what lets it answer.
struct FakeParticipant {
    /// The runs that it was asked about.
    plans: Rc<RefCell<Vec<TestRunPlan>>>,
    /// The ends that it was told of.
    ends: Rc<RefCell<Vec<TestRunEnd>>>,
    /// Lets one preparation answer.
    prepared: Sender<()>,
    /// Lets it be done after one run.
    finished: Sender<()>,
}

impl FakeParticipant {
    /// Has a feature take part in the runs of `shell`. It answers when the test says so.
    fn register(shell: &TestExplorerShell) -> Self {
        let (prepared, may_prepare): (Sender<()>, Receiver<()>) = async_channel::unbounded();
        let (finished, may_finish): (Sender<()>, Receiver<()>) = async_channel::unbounded();
        let participant = Self { plans: Rc::default(), ends: Rc::default(), prepared, finished };
        let (plans, ends) = (Rc::clone(&participant.plans), Rc::clone(&participant.ends));
        shell.context.update(|app| {
            let prepare = Rc::new(move |plan: &TestRunPlan, prepare_app: &mut App| {
                plans.borrow_mut().push(plan.clone());
                let waited = may_prepare.clone();
                prepare_app.background_spawn(async move {
                    let _said = waited.recv().await;
                    vec![counter()]
                })
            });
            let finish = Rc::new(move |end: TestRunEnd, finish_app: &mut App| -> Task<()> {
                ends.borrow_mut().push(end);
                let waited = may_finish.clone();
                finish_app.background_spawn(async move {
                    let _said = waited.recv().await;
                })
            });
            TestRuns::register(app, TestRunParticipant { name: "Counting", prepare, finish });
        });
        participant
    }

    /// Lets the feature answer everything it is asked from now on at once.
    fn answer_at_once(&self) {
        self.prepared.close();
        self.finished.close();
    }
}

/// Returns the collector of the feature.
fn counter() -> TestCollector {
    TestCollector {
        name: "Counter".to_owned(),
        in_process_type_name: "Counting.InProcess".to_owned(),
        assembly_path: "/tools/counting.dll".to_owned(),
        dotnet_framework_assembly_path: None,
        settings: Vec::new(),
        files_folder: "/results/files".to_owned(),
        kept_folder: "/results/kept".to_owned(),
        kept_assembly_names: Vec::new(),
    }
}

/// Returns the message with what the collector left.
fn collected() -> TestsCollectedNotification {
    TestsCollectedNotification {
        request_id: REQUEST,
        collector_name: "Counter".to_owned(),
        project_path: PROJECT.to_owned(),
        target_framework: FRAMEWORK.to_owned(),
        file_paths: vec!["/results/files/0-0-counts.json".to_owned()],
        messages: vec![TestOutput { severity: TestOutputSeverity::Warning, text: "no symbols".to_owned() }],
    }
}

/// Covers TESTEXP-100: the feature is asked before the test process starts, its collector takes part, and it gets what the collector left.
#[test]
fn run_when_a_feature_takes_part_should_run_with_its_collector_and_tell_it_the_end() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let participant = FakeParticipant::register(&shell);
    let adds = test_named(&tests, "Adds_the_price");
    shell.run("test.run", &[("fullNames", "Shop.Tests.Orders.CartTests.Adds_the_price")]);
    shell.context.run_until_parked();
    let is_started_early = shell.host.try_next_start().is_some();

    // Act
    participant.answer_at_once();
    shell.context.run_until_parked();
    let (mut process, joined) = shell.next_host();
    let request = process.receive();
    for message in [
        run_started(1),
        results(&[], vec![result_of(adds, TestOutcome::Failed, None)]),
        MessageFromHost::TestsCollectedNotification(collected()),
        run_ended(TestRequestOutcome::Completed),
    ] {
        process.send(&message).expect("the host is listened to");
    }

    // Assert
    assert!(has_ended(&shell), "{}", shell.state(RUN_STATE));
    assert!(!is_started_early);
    let MessageToHost::UseTestCollectorsNotification(joining) = joined else { panic!("the collectors come first: {joined:?}") };
    assert_eq!((joining.request_id, joining.collectors), (REQUEST, vec![counter()]));
    assert!(matches!(request, Some(MessageToHost::RunTestsRequest(_))), "{request:?}");
    let plans = participant.plans.borrow();
    let plan = plans.first().expect("the feature was asked");
    assert_eq!((plans.len(), plan.build_number, plan.test_count), (1, None, Some(1)));
    assert_eq!(plan.projects.as_ref().map(Vec::len), Some(1));
    let expected = TestRunEnd { number: plan.number, ending: TestRunEnding::Completed, test_count: 1, failed_count: 1, collected: vec![collected()] };
    assert_eq!(*participant.ends.borrow(), [expected]);
    assert!(!shell.output_lines().iter().any(|line| line.contains("no symbols")), "{:?}", shell.output_lines());
}

/// Covers TESTEXP-100 and COVERAGE-011: until the feature is done the run goes on for everybody and no build can start.
#[test]
fn run_when_the_feature_is_not_done_should_hold_builds_off_and_not_count_as_ended() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let participant = FakeParticipant::register(&shell);
    participant.prepared.close();
    shell.run(RUN_ALL, &[]);
    let (mut process, _) = shell.next_host();
    let all = tests.iter().map(|test| result_of(test, TestOutcome::Passed, None)).collect();
    for message in [run_started(5), results(&[], all), run_ended(TestRequestOutcome::Completed)] {
        process.send(&message).expect("the host is listened to");
    }

    // Act
    let is_told = shell.wait_until(|_| !participant.ends.borrow().is_empty());
    let (was_running, was_held) = (shell.run_state("isRunning"), shell.build_hold().is_some());
    participant.finished.close();

    // Assert
    assert!(is_told);
    assert_eq!((was_running, was_held), (json!(true), true));
    assert!(has_ended(&shell), "{}", shell.state(RUN_STATE));
    assert_eq!((shell.last_run("ending"), shell.build_hold()), (json!("finished"), None));
}

/// Covers TESTEXP-100: a feature that never answers keeps neither the tests nor what follows them.
#[test]
fn run_when_the_feature_never_answers_should_go_on_without_it_and_say_so() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let participant = FakeParticipant::register(&shell);
    shell.run(RUN_ALL, &[]);
    shell.context.run_until_parked();
    shell.context.executor().advance_clock(TestRuns::PREPARE_LIMIT);

    // Act
    let (mut process, request) = shell.next_host();
    let all = tests.iter().map(|test| result_of(test, TestOutcome::Passed, None)).collect();
    for message in [run_started(5), results(&[], all), run_ended(TestRequestOutcome::Completed)] {
        process.send(&message).expect("the host is listened to");
    }
    let is_told = shell.wait_until(|_| !participant.ends.borrow().is_empty());
    shell.context.executor().advance_clock(TestRuns::FINISH_LIMIT);

    // Assert
    assert!(matches!(request, MessageToHost::RunTestsRequest(_)), "{request:?}");
    assert!(is_told && has_ended(&shell), "{}", shell.state(RUN_STATE));
    let lines = shell.output_lines();
    assert_eq!(lines.iter().filter(|line| line.contains("Counting")).count(), 2, "{lines:?}");
}

/// Covers TESTEXP-100: a run that is cancelled, or whose process stops, is told as such, after the process is gone.
#[test]
fn run_when_it_does_not_complete_should_tell_the_feature_how_it_ended() {
    for (is_cancelled, expected) in [(true, TestRunEnding::Cancelled), (false, TestRunEnding::BrokenOff)] {
        // Arrange
        let (shell, _) = shell_with_found_tests();
        let participant = FakeParticipant::register(&shell);
        participant.answer_at_once();
        shell.run(RUN_ALL, &[]);
        let (process, _) = shell.next_host();

        // Act
        if is_cancelled {
            shell.run("test.cancel", &[]);
        }
        process.exit();

        // Assert
        assert!(has_ended(&shell), "{}", shell.state(RUN_STATE));
        let endings: Vec<TestRunEnding> = participant.ends.borrow().iter().map(|end| end.ending).collect();
        assert_eq!(endings, [expected]);
    }
}

/// Covers TESTEXP-100: closing the solution ends the run for the feature too, and builds wait until it has put back what it changed.
#[test]
fn close_solution_when_a_run_goes_on_should_tell_the_feature_and_hold_builds_off_until_it_is_done() {
    // Arrange
    let (mut shell, _) = shell_with_found_tests();
    let participant = FakeParticipant::register(&shell);
    participant.prepared.close();
    shell.run(RUN_ALL, &[]);
    let (_process, _) = shell.next_host();

    // Act
    shell.close_solution();
    let is_told = shell.wait_until(|_| !participant.ends.borrow().is_empty());
    let was_held = shell.build_hold().is_some();
    participant.finished.close();

    // Assert
    assert!(is_told && was_held);
    assert_eq!(participant.ends.borrow().first().map(|end| end.ending), Some(TestRunEnding::SolutionClosed));
    assert!(shell.wait_until(|waiting| waiting.build_hold().is_none()));
}

/// Covers TESTEXP-100: a run whose build failed has no tests, so nobody takes part in it.
#[test]
fn run_when_the_build_failed_should_not_ask_the_feature() {
    // Arrange
    let (shell, _) = shell_with_found_tests();
    let participant = FakeParticipant::register(&shell);
    participant.answer_at_once();
    let _builds = shell.add_build_commands().expect("the commands can be added");
    shell.run(RUN_ALL, &[]);

    // Act
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: false, rebuilt_project_paths: [].into() });

    // Assert
    assert!(has_ended(&shell), "{}", shell.state(RUN_STATE));
    assert!(participant.plans.borrow().is_empty() && participant.ends.borrow().is_empty());
}

/// Covers TESTEXP-100: the feature learns which build was tested, and each run has a number of its own.
#[test]
fn run_when_the_solution_was_built_should_name_the_build_and_give_each_run_its_number() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let participant = FakeParticipant::register(&shell);
    participant.answer_at_once();
    let _builds = shell.add_build_commands().expect("the commands can be added");
    let names = ["Adds_the_price"];

    // Act
    for number in 1..=2 {
        shell.run("test.run", &[("fullNames", "Shop.Tests.Orders.CartTests.Adds_the_price")]);
        shell.report_build(SolutionBuildEvent::Ended { number, has_succeeded: true, rebuilt_project_paths: [].into() });
        play_run(&shell, &tests, &names, TestOutcome::Passed);
    }

    // Assert
    let plans = participant.plans.borrow();
    assert_eq!(plans.iter().map(|plan| plan.build_number).collect::<Vec<_>>(), [Some(1), Some(2)]);
    assert_ne!(plans.first().map(|plan| plan.number), plans.last().map(|plan| plan.number));
}
