//! Integration tests for running tests with a host of their own (TESTEXP-003 to TESTEXP-005, TESTEXP-030, TESTEXP-032 to TESTEXP-039, TESTEXP-110,
//! TESTEXP-112 and TESTEXP-124 to TESTEXP-129). A fake host plays the process: what it is asked and what the list shows of what it says.

use std::{path::PathBuf, sync::Arc};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::{CancelRequestNotification, MessageToHost, TestOutcome, TestOutputSeverity, TestRequestOutcome};
use rustide_test_explorer::TestItem;
use rustide_user_interface::{CommandDispatcher, Evaluations, FileSentences, OutputService, SolutionBuildEvent, SolutionBuilds, StatusMessage};
use rustide_workspace::{AgentChange, fixtures::FakeHostProcess};
use serde_json::{Value, json};

use crate::{
    test_explorer_shell::{RUN_STATE, TestExplorerShell, sample_tests},
    test_host::{REQUEST, asked_identifiers, output, result_of, results, run_ended, run_request, run_started, test_named},
};

/// Runs all tests.
const RUN_ALL: &str = "test.run-all";

/// Runs the selected tests, or those that its arguments name.
const RUN: &str = "test.run";

/// Cancels the run.
const CANCEL: &str = "test.cancel";

/// Returns a shell with a solution open whose tests, those of [`sample_tests`], a host has found, and the tests.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
pub(crate) fn shell_with_found_tests() -> (TestExplorerShell, Vec<TestItem>) {
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let tests = sample_tests();
    shell.open_solution_with(&tests);
    (shell, tests)
}

/// Returns the identifiers of the tests of `tests` that the list names with one of `names`, sorted.
pub(crate) fn identifiers_of(tests: &[TestItem], names: &[&str]) -> Vec<String> {
    let mut identifiers: Vec<String> = names.iter().map(|name| test_named(tests, name).identifier.clone()).collect();
    identifiers.sort();
    identifiers
}

/// Returns whether the run that goes on in `shell` has ended, also for the rows of the list.
pub(crate) fn has_ended(shell: &TestExplorerShell) -> bool {
    shell.wait_until(|waiting| waiting.run_state("isRunning") == json!(false))
}

/// Plays the host of a run of `shell` to its end: it runs the tests of `tests` named `names`, which all end as `outcome`. Returns what the host was asked.
///
/// # Panics
///
/// Panics when the host is not listened to or the run does not end in time, which makes the test fail.
#[expect(clippy::expect_used, reason = "a host that is not listened to must fail the test that plays it")]
pub(crate) fn play_run(shell: &TestExplorerShell, tests: &[TestItem], names: &[&str], outcome: TestOutcome) -> MessageToHost {
    let (mut process, request) = shell.next_host();
    let all = names.iter().map(|name| result_of(test_named(tests, name), outcome, None)).collect();
    process.send(&run_started(u32::try_from(names.len()).unwrap_or(u32::MAX))).expect("the host is listened to");
    process.send(&results(&[], all)).expect("the host is listened to");
    process.send(&run_ended(TestRequestOutcome::Completed)).expect("the host is listened to");
    assert!(has_ended(shell), "{}", shell.state(RUN_STATE));
    request
}

/// Starts a run of all tests in `shell` and returns its host once the host has said that the run of the five tests begins.
///
/// # Panics
///
/// Panics when the run does not start or the host is not listened to, which makes the test fail.
#[expect(clippy::expect_used, reason = "a host that is not listened to must fail the test that plays it")]
fn start_run_of_all(shell: &TestExplorerShell) -> FakeHostProcess {
    assert!(matches!(shell.run(RUN_ALL, &[]), CommandOutcome::Started { .. }));
    let (mut process, _) = shell.next_host();
    process.send(&run_started(5)).expect("the host is listened to");
    assert!(shell.wait_until(|waiting| waiting.run_state("phase") == json!("running")), "{}", shell.state(RUN_STATE));
    process
}

/// Covers TESTEXP-030, TESTEXP-033, TESTEXP-003 to TESTEXP-005, TESTEXP-035, TESTEXP-112, TESTEXP-124 and TESTEXP-125: Run All Tests starts a run, whose
/// number it returns, in a host that is asked for all tests. The tests wait, run and get their results as the host says, the first button of the toolbar is
/// Cancel meanwhile, and nobody can build or start another run.
#[test]
fn run_all_when_tests_are_found_should_run_them_in_a_host_and_show_how_far_the_run_is() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let [adds, removes, first_case, second_case, starts] =
        ["Adds_the_price", "Removes_an_item", "Counts(points: 1)", "Counts(points: 2)", "Starts_at_zero"].map(|name| test_named(&tests, name));
    let button_before = shell.first_button();

    // Act
    let outcome = shell.run(RUN_ALL, &[]);
    let (mut process, request) = shell.next_host();
    let before_the_host_answers =
        (shell.run_state("isRunning"), shell.run_state("phase"), shell.window_state("statusLine"), shell.window_state("progressLine"), shell.first_button());
    let (is_run_all_enabled, hold) = (shell.is_enabled(RUN_ALL), shell.build_hold());
    process.send(&run_started(5)).expect("the host is listened to");
    let is_running = shell.wait_until(|waiting| waiting.run_state("phase") == json!("running"));
    let when_it_begins = (shell.fields("progress"), shell.window_state("statusLine"), shell.window_state("progressLine"));
    process.send(&results(&[adds, removes], vec![result_of(adds, TestOutcome::Passed, None)])).expect("the host is listened to");
    let has_one = shell.wait_until(|waiting| waiting.run_state("finishedCount") == json!(1));
    let with_one = (shell.row("Adds_the_price"), shell.row("Removes_an_item"), shell.row("Starts_at_zero"), shell.window_state("statusLine"));
    let rest = vec![
        result_of(removes, TestOutcome::Failed, Some("Expected 3, but was 2.")),
        result_of(first_case, TestOutcome::Skipped, None),
        result_of(second_case, TestOutcome::Passed, None),
        result_of(starts, TestOutcome::Passed, None),
    ];
    process.send(&results(&[first_case, second_case, starts], rest)).expect("the host is listened to");
    process.send(&run_ended(TestRequestOutcome::Completed)).expect("the host is listened to");
    let is_over = has_ended(&shell);

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(run_request(&request).is_some_and(|asked| asked.request_id == REQUEST && asked.projects.is_none()), "{request:?}");
    assert_eq!(button_before, "test.run-all-in-view");
    assert_eq!(before_the_host_answers, (json!(true), json!("finding"), json!("Looking for tests: 0 found"), json!("moving"), CANCEL.to_owned()));
    assert!(!is_run_all_enabled && hold.is_some(), "{hold:?}");
    assert!(is_running && has_one && is_over, "{}", shell.state(RUN_STATE));
    let (progress, status_at_first, progress_line) = when_it_begins;
    assert!(progress.iter().all(|(_, shown)| *shown == json!("waiting")), "{progress:?}");
    assert_eq!((status_at_first, progress_line), (json!("Running tests: 0 of 5 finished"), json!("growing")));
    let (passed, running, waiting, status_with_one) = with_one;
    assert_eq!((passed.get("state"), passed.get("progress")), (Some(&json!("passed")), Some(&Value::Null)));
    assert_eq!((running.get("progress"), waiting.get("progress")), (Some(&json!("running")), Some(&json!("waiting"))));
    assert_eq!(status_with_one, json!("Running tests: 1 of 5 finished"));
    let last = shell.run_state("last");
    let counts = ["number", "ending", "passedCount", "failedCount", "skippedCount"].map(|field| last.get(field).cloned().unwrap_or_default());
    assert_eq!(counts, [json!(1), json!("finished"), json!(3), json!(1), json!(1)]);
    let status_line = shell.window_state("statusLine").as_str().unwrap_or_default().to_owned();
    assert!(status_line.starts_with("Finished: 5 tests in ") && status_line.ends_with("(3 passed, 1 failed, 1 skipped)"), "{status_line}");
    assert_eq!(shell.row("Removes_an_item").get("message"), Some(&json!("Expected 3, but was 2.")));
    assert!(shell.fields("progress").iter().all(|(_, shown)| shown.is_null()));
    assert_eq!((shell.first_button(), shell.window_state("progressLine")), ("test.run-all-in-view".to_owned(), Value::Null));
    assert!(shell.is_enabled(RUN_ALL) && shell.is_enabled("test.repeat-last-run") && shell.build_hold().is_none());
    let lines = shell.output_lines();
    assert_eq!((lines.first().map(String::as_str), lines.last()), (Some("Test run 1 started."), Some(&status_line)));
}

/// Covers TESTEXP-030 and TESTEXP-110: Run takes the rows or the full names it is given, and the host is asked for the tests in them only: those of a group,
/// and every case of a method.
#[test]
fn run_when_a_row_or_full_names_are_given_should_ask_the_host_for_those_tests_only() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let (of_class, of_method) = (["Adds_the_price", "Removes_an_item"], ["Counts(points: 1)", "Counts(points: 2)"]);

    // Act
    let by_row = shell.run_on(RUN, "CartTests (2)");
    let asked_by_row = play_run(&shell, &tests, &of_class, TestOutcome::Passed);
    let by_name = shell.run(RUN, &[("fullNames", "Shop.Tests.Orders.ScoreTests.Counts\n")]);
    let asked_by_name = play_run(&shell, &tests, &of_method, TestOutcome::Passed);

    // Assert
    assert_eq!((by_row, by_name), (CommandOutcome::Started { operation: 1 }, CommandOutcome::Started { operation: 2 }));
    assert_eq!(run_request(&asked_by_row).and_then(asked_identifiers), Some(identifiers_of(&tests, &of_class)));
    assert_eq!(run_request(&asked_by_name).and_then(asked_identifiers), Some(identifiers_of(&tests, &of_method)));
    let states = shell.fields("state");
    let not_run: Vec<&str> = states.iter().filter(|(_, state)| *state == json!("notRun")).map(|(name, _)| name.as_str()).collect();
    assert_eq!(not_run, ["Starts_at_zero"]);
}

/// Covers TESTEXP-030 and TESTEXP-002: Run Failed Tests runs the tests that failed, Run Passed Tests those that passed, and Repeat Last Run the tests of
/// the run before, whatever their results are by then.
#[test]
fn run_failed_when_tests_failed_should_run_those_and_repeat_last_run_should_run_the_same_again() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let (failed, passed) = (["Removes_an_item", "Starts_at_zero"], ["Adds_the_price"]);
    shell.run(RUN, &[("fullNames", "Shop.Tests.Orders.CartTests.Removes_an_item\nShop.Tests.Orders.ScoreTests.Starts_at_zero")]);
    play_run(&shell, &tests, &failed, TestOutcome::Failed);
    shell.run(RUN, &[("fullNames", "Shop.Tests.Orders.CartTests.Adds_the_price")]);
    play_run(&shell, &tests, &passed, TestOutcome::Passed);

    // Act
    shell.run("test.run-failed", &[]);
    let asked_for_failed = play_run(&shell, &tests, &failed, TestOutcome::Passed);
    shell.run("test.repeat-last-run", &[]);
    let asked_again = play_run(&shell, &tests, &failed, TestOutcome::Passed);
    shell.run("test.run-not-run", &[]);
    let asked_for_not_run = play_run(&shell, &tests, &["Counts(points: 1)", "Counts(points: 2)"], TestOutcome::Passed);

    // Assert
    assert_eq!(run_request(&asked_for_failed).and_then(asked_identifiers), Some(identifiers_of(&tests, &failed)));
    assert_eq!(run_request(&asked_again).and_then(asked_identifiers), Some(identifiers_of(&tests, &failed)));
    assert_eq!(run_request(&asked_for_not_run).and_then(asked_identifiers), Some(identifiers_of(&tests, &["Counts(points: 1)", "Counts(points: 2)"])));
    assert_eq!(shell.run_state("last").get("number"), Some(&json!(5)));
}

/// Covers TESTEXP-030, TESTEXP-014 and AGENTS.md rule 30: a command that has nothing to run says so and starts no run.
#[test]
fn run_when_there_is_nothing_for_the_command_to_run_should_fail_and_start_no_run() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    let without_solution = TestExplorerShell::new().expect("the shell can be set up");
    let commands = ["test.run-failed", "test.run-passed", "test.repeat-last-run", RUN];

    // Act
    let outcomes = commands.map(|command| shell.run(command, &[]));
    let with_no_names = shell.run(RUN, &[("fullNames", " \n")]);
    let outside_a_solution = without_solution.run(RUN_ALL, &[]);

    // Assert
    for (command, outcome) in commands.into_iter().zip(outcomes).chain([(RUN, with_no_names), (RUN_ALL, outside_a_solution)]) {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.ends_with('.')), "{command}: {outcome:?}");
    }
    assert_eq!((shell.run_state("isRunning"), shell.run_state("last")), (json!(false), Value::Null));
}

/// Covers TESTEXP-110: when no test has one of the given names, the run ends at once, without a host, and says that it ran nothing.
#[test]
fn run_when_no_test_has_a_given_name_should_end_the_run_without_tests() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();

    // Act
    let outcome = shell.run(RUN, &[("fullNames", "Shop.Tests.Orders.Nothing")]);
    let is_over = has_ended(&shell);

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("noTests"));
    assert_eq!(shell.window_state("statusLine"), shell.last_run("message"));
    assert!(shell.window_state("statusLine").as_str().is_some_and(|text| text.starts_with("No tests were run")));
    assert_eq!(shell.build_hold(), None);
}

/// Covers TESTEXP-032, TESTEXP-003 and TESTEXP-035: a run builds the solution first, with the command of the feature that builds, and waits for that build.
/// Meanwhile the first button stays what it was and nothing holds builds off. When the build has succeeded, the host is started.
#[test]
fn run_when_the_solution_can_be_built_should_build_it_first_and_run_the_tests_when_that_succeeded() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let builds = shell.add_build_commands().expect("the commands can be added");

    // Act
    let outcome = shell.run(RUN_ALL, &[]);
    let during_the_build =
        (shell.run_state("phase"), shell.window_state("statusLine"), shell.window_state("progressLine"), shell.first_button(), shell.build_hold());
    let other_build = SolutionBuildEvent::Ended { number: 9, has_succeeded: true, rebuilt_project_paths: Arc::default() };
    shell.report_build(other_build);
    let after_another_build = shell.run_state("phase");
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() });
    let after_the_build = (shell.run_state("phase"), shell.build_hold().is_some());
    let names: Vec<&str> = tests.iter().map(|test| test.name.as_str()).collect();
    let request = play_run(&shell, &tests, &names, TestOutcome::Passed);

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert_eq!(*builds.started.borrow(), [1]);
    let expected = (json!("building"), json!("Waiting for the build to finish"), json!("moving"), "test.run-all-in-view".to_owned(), None);
    assert_eq!(during_the_build, expected);
    assert_eq!(after_another_build, json!("building"));
    assert_eq!(after_the_build, (json!("finding"), true));
    assert!(run_request(&request).is_some(), "{request:?}");
    assert_eq!(shell.last_run("ending"), json!("finished"));
}

/// Covers TESTEXP-032 and TESTEXP-037: the build of a run is marked as a step of it, so that the feature that builds leaves the windows alone, and a build
/// that a person starts by itself is not. The run does not choose the output "Tests".
#[test]
fn run_when_it_builds_should_mark_the_build_as_a_step_and_leave_the_chosen_output() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let builds = shell.add_build_commands().expect("the commands can be added");
    shell.context.update(|app| OutputService::register(app, "Build").map(drop)).expect("nothing else has the name");
    let is_chosen = shell.context.update(|app| OutputService::choose(app, "Build"));

    // Act
    shell.run(RUN_ALL, &[]);
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() });
    let names: Vec<&str> = tests.iter().map(|test| test.name.as_str()).collect();
    play_run(&shell, &tests, &names, TestOutcome::Passed);
    let chosen_after_the_run = shell.state("output.text").get("selected").cloned();
    shell.run("build.build-solution", &[]);

    // Assert
    assert!(is_chosen);
    assert_eq!(chosen_after_the_run, Some(json!("Build")));
    assert_eq!(*builds.steps.borrow(), [true, false]);
}

/// Covers TESTEXP-032 and TESTEXP-004: when the build does not succeed, no test runs, and the status line and the status bar say why.
#[test]
fn run_when_the_build_does_not_succeed_should_run_no_tests_and_say_why() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    shell.add_build_commands().expect("the commands can be added");

    // Act
    shell.run(RUN_ALL, &[]);
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: false, rebuilt_project_paths: Arc::default() });
    let is_over = has_ended(&shell);

    // Assert
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!((shell.last_run("ending"), shell.last_run("testCount")), (json!("buildFailed"), json!(0)));
    let status_line = shell.window_state("statusLine").as_str().unwrap_or_default().to_owned();
    assert!(status_line.starts_with("No tests were run") && status_line.contains("build"), "{status_line}");
    assert_eq!(shell.status_bar(), status_line);
    assert_eq!(shell.output_lines().last(), Some(&status_line));
    assert!(shell.host.try_next_start().is_none(), "no host is started");
    assert!(shell.fields("state").iter().all(|(_, state)| *state == json!("notRun")));
}

/// Covers TESTEXP-032 with BUILD-021: when the build did not start because a file could not be saved, the status bar says which and why, and an agent that may
/// not use the file reads no name (FILECMD-053).
#[test]
fn run_when_a_file_cannot_be_saved_before_the_build_should_name_it_in_the_status_bar_to_the_person_only() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    shell.add_build_commands().expect("the commands can be added");
    let mut reason = FileSentences::about_saving();
    reason.add_naming("Zanzibar.cs could not be saved: the disk is full.".to_owned(), vec![(PathBuf::from("/elsewhere/Zanzibar.cs"), None)]);

    // Act
    shell.run(RUN_ALL, &[]);
    shell.context.update(|app| SolutionBuilds::note_not_started(app, 1, reason));
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: false, rebuilt_project_paths: Arc::default() });
    let is_over = has_ended(&shell);

    // Assert
    assert!(is_over, "{}", shell.state(RUN_STATE));
    let status = shell.status_bar();
    assert!(status.starts_with("No tests were run") && status.contains("Zanzibar.cs could not be saved: the disk is full"), "{status}");
    let of_an_agent = shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |reader| StatusMessage::text_for_reader(reader)));
    assert!(of_an_agent.starts_with("No tests were run") && of_an_agent.contains("A file could not be saved."), "{of_an_agent}");
    assert!(!of_an_agent.contains("Zanzibar"), "{of_an_agent}");
}

/// Covers TESTEXP-003 and TESTEXP-034: a run can be cancelled while its build goes on. That build is cancelled, and the run ends with it.
#[test]
fn cancel_when_the_build_before_a_run_goes_on_should_cancel_the_build_and_end_the_run_with_it() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    let builds = shell.add_build_commands().expect("the commands can be added");
    shell.run(RUN_ALL, &[]);
    let could_cancel = shell.is_enabled(CANCEL);

    // Act
    let outcome = shell.run(CANCEL, &[]);
    let while_cancelling = (shell.run_state("isCancelling"), shell.is_enabled(CANCEL), shell.run_state("isRunning"));
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: false, rebuilt_project_paths: Arc::default() });
    let is_over = has_ended(&shell);

    // Assert
    assert!(could_cancel);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(builds.cancel_count.get(), 1);
    assert_eq!(while_cancelling, (json!(true), false, json!(true)));
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("cancelled"));
    assert!(shell.host.try_next_start().is_none(), "no host is started");
}

/// Covers TESTEXP-034 and TESTEXP-129: Cancel asks the host to stop. The results that arrived stay, and a test that had not finished is as it was before
/// the run.
#[test]
fn cancel_when_tests_run_should_ask_the_host_to_stop_and_keep_the_results_that_arrived() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let (adds, removes) = (test_named(&tests, "Adds_the_price"), test_named(&tests, "Removes_an_item"));
    let mut process = start_run_of_all(&shell);
    process.send(&results(&[adds, removes], vec![result_of(adds, TestOutcome::Passed, None)])).expect("the host is listened to");
    let has_one = shell.wait_until(|waiting| waiting.run_state("finishedCount") == json!(1));

    // Act
    let outcome = shell.run(CANCEL, &[]);
    let asked = process.receive();
    let second = shell.run(CANCEL, &[]);
    process.send(&run_ended(TestRequestOutcome::Cancelled)).expect("the host is listened to");
    let is_over = has_ended(&shell);

    // Assert
    assert!(has_one && is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(asked, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: REQUEST })));
    assert!(matches!(second, CommandOutcome::Failed { .. }), "{second:?}");
    assert_eq!(shell.last_run("ending"), json!("cancelled"));
    assert_eq!(shell.window_state("statusLine"), json!("Cancelled: 1 of 5 tests finished"));
    let unfinished = shell.row("Removes_an_item");
    assert_eq!(shell.row("Adds_the_price").get("state"), Some(&json!("passed")));
    assert_eq!((unfinished.get("state"), unfinished.get("progress")), (Some(&json!("notRun")), Some(&Value::Null)));
    assert_eq!(shell.build_hold(), None);
}

/// Covers TESTEXP-039: a host that was asked to stop and does not say in time that it has is ended, and the run ends as cancelled.
#[test]
fn cancel_when_the_host_does_not_stop_in_time_should_end_it_and_the_run() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    let mut process = start_run_of_all(&shell);

    // Act
    let outcome = shell.run(CANCEL, &[]);
    let is_over = has_ended(&shell);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("cancelled"));
    assert!(process.wait_until_closed(), "the host is ended");
    assert!(shell.fields("progress").iter().all(|(_, shown)| shown.is_null()));
}

/// Covers TESTEXP-036, TESTEXP-125 and TESTEXP-128: when the host ends without having said how the run ended, the run is broken off. The tests that had not
/// finished have failed, with a sentence that says why, and the results that arrived stay.
#[test]
fn run_when_the_host_ends_without_a_word_should_break_the_run_off_and_fail_the_unfinished_tests() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let (adds, removes) = (test_named(&tests, "Adds_the_price"), test_named(&tests, "Removes_an_item"));
    let mut process = start_run_of_all(&shell);
    process.send(&results(&[adds, removes], vec![result_of(adds, TestOutcome::Passed, None)])).expect("the host is listened to");
    let has_one = shell.wait_until(|waiting| waiting.run_state("finishedCount") == json!(1));

    // Act
    process.exit();
    let is_over = has_ended(&shell);

    // Assert
    assert!(has_one && is_over, "{}", shell.state(RUN_STATE));
    assert_eq!((shell.last_run("ending"), shell.last_run("failedCount")), (json!("brokenOff"), json!(4)));
    let status_line = shell.window_state("statusLine").as_str().unwrap_or_default().to_owned();
    assert!(status_line.starts_with("The test process stopped"), "{status_line}");
    assert_eq!(shell.output_lines().last(), Some(&status_line));
    assert_eq!(shell.row("Adds_the_price").get("state"), Some(&json!("passed")));
    for name in ["Removes_an_item", "Starts_at_zero", "Counts(points: 1)", "Counts(points: 2)"] {
        let row = shell.row(name);
        assert_eq!(row.get("state"), Some(&json!("failed")), "{name}");
        assert!(row.get("message").and_then(Value::as_str).is_some_and(|message| message.contains("process")), "{name}: {row}");
    }
    assert_eq!(shell.build_hold(), None);
}

/// Covers TESTEXP-128 and TESTEXP-130: a host that says what is no message is not listened to any longer, and the run is broken off.
#[test]
fn run_when_the_host_says_what_is_no_message_should_break_the_run_off() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    let mut process = start_run_of_all(&shell);

    // Act
    process.send_bytes(b"this is no message\n").expect("the host is listened to");
    let is_over = has_ended(&shell);

    // Assert
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("brokenOff"));
    assert!(shell.window_state("statusLine").as_str().is_some_and(|text| text.contains("could not be understood")));
    assert!(shell.fields("state").iter().all(|(_, state)| *state == json!("failed")));
}

/// Covers TESTEXP-126, TESTEXP-037 and TESTEXP-004: a run empties the "Tests" output and writes there what its host writes, between a line that says that it
/// began and one that says how it ended. The warnings and the errors among it are counted at the right end of the status line.
#[test]
fn run_when_the_host_writes_texts_should_show_them_in_the_output_and_count_warnings_and_errors() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    shell.run(RUN_ALL, &[]);
    let (mut earlier, _) = shell.next_host();
    earlier.send(&output(TestOutputSeverity::Warning, "A text of the run before.")).expect("the host is listened to");
    earlier.send(&run_started(0)).expect("the host is listened to");
    earlier.send(&run_ended(TestRequestOutcome::Completed)).expect("the host is listened to");
    let is_first_over = has_ended(&shell);

    // Act
    shell.run(RUN_ALL, &[]);
    let (mut process, _) = shell.next_host();
    process.send(&output(TestOutputSeverity::Information, "Shop.Tests has 5 tests.")).expect("the host is listened to");
    process.send(&output(TestOutputSeverity::Warning, "One test takes long.")).expect("the host is listened to");
    process.send(&output(TestOutputSeverity::Error, "A file is missing.")).expect("the host is listened to");
    process.send(&output(TestOutputSeverity::Warning, "Another test takes long.")).expect("the host is listened to");
    let has_counted = shell.wait_until(|waiting| waiting.run_state("warningCount") == json!(2) && waiting.run_state("errorCount") == json!(1));
    let counts_meanwhile = shell.window_state("statusCounts");
    process.send(&run_started(5)).expect("the host is listened to");
    let all = tests.iter().map(|test| result_of(test, TestOutcome::Passed, None)).collect();
    process.send(&results(&[], all)).expect("the host is listened to");
    process.send(&run_ended(TestRequestOutcome::Completed)).expect("the host is listened to");
    let is_over = has_ended(&shell);

    // Assert
    assert!(is_first_over && has_counted && is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(counts_meanwhile, json!(["2 Warnings", "1 Error"]));
    assert_eq!(shell.window_state("statusCounts"), json!(["2 Warnings", "1 Error"]));
    let lines = shell.output_lines();
    let status_line = shell.window_state("statusLine").as_str().unwrap_or_default().to_owned();
    let expected =
        ["Test run 2 started.", "Shop.Tests has 5 tests.", "One test takes long.", "A file is missing.", "Another test takes long.", status_line.as_str()];
    assert_eq!(lines, expected);
}

/// Covers TESTEXP-037: when something else has an output named "Tests" by the time tests are looked for, they are found and run all the same, and nothing
/// of it is written to that output.
#[test]
fn run_when_something_else_has_the_output_named_tests_should_run_the_tests_and_write_nothing_there() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let other = shell.take_output_name().expect("nothing has the name before tests are looked for");
    let tests = sample_tests();
    shell.open_solution_with(&tests);

    // Act
    let outcome = shell.run(RUN_ALL, &[]);
    let (mut process, _) = shell.next_host();
    process.send(&output(TestOutputSeverity::Information, "Shop.Tests has 5 tests.")).expect("the host is listened to");
    process.send(&run_started(5)).expect("the host is listened to");
    let all = tests.iter().map(|test| result_of(test, TestOutcome::Passed, None)).collect();
    process.send(&results(&[], all)).expect("the host is listened to");
    process.send(&run_ended(TestRequestOutcome::Completed)).expect("the host is listened to");
    let is_over = has_ended(&shell);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }) && is_over, "{outcome:?}: {}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("finished"));
    assert_eq!(other.snapshot().line_count(), 0);
}

/// Covers TESTEXP-035: while a run goes on, no other run starts.
#[test]
fn run_when_a_run_goes_on_should_start_no_second_run() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    let _process = start_run_of_all(&shell);
    let commands = [RUN_ALL, "test.run-all-in-view", RUN, "test.run-not-run", "test.repeat-last-run"];

    // Act
    let outcomes = commands.map(|command| shell.run(command, &[]));

    // Assert
    for (command, outcome) in commands.into_iter().zip(outcomes) {
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert!(!shell.is_enabled(command), "{command}");
    }
    assert_eq!((shell.run_state("number"), shell.run_state("isRunning")), (json!(1), json!(true)));
}

/// Covers TESTEXP-014, TESTEXP-035 and TESTEXP-039: when the solution is closed during a run, the host is ended, nothing of the run stays, and builds are
/// held off no longer.
#[test]
fn close_when_tests_run_should_end_the_host_and_let_builds_go_on() {
    // Arrange
    let (mut shell, _tests) = shell_with_found_tests();
    let mut process = start_run_of_all(&shell);
    let was_held = shell.build_hold().is_some();

    // Act
    shell.close_solution();

    // Assert
    assert!(was_held);
    assert_eq!((shell.run_state("isRunning"), shell.run_state("last"), shell.rows()), (json!(false), Value::Null, Vec::new()));
    assert_eq!((shell.build_hold(), shell.window_state("statusLine")), (None, json!("Ready")));
    assert!(process.wait_until_closed(), "the host is ended");
}

/// Covers TESTEXP-032 with BUILD-074 and MCPOPTIONS-061: a person runs the tests, and an agent that has written a project file answers a question about the
/// build. The build has gone on for that agent, so the run does too: it needs what a run of the agent would, and starts no host without it. After a build that
/// has gone on for the person it does.
#[test]
fn run_all_when_the_build_of_a_person_has_gone_on_for_an_agent_should_go_on_for_that_agent() {
    for (origin, is_expected_to_run) in [(CommandOrigin::Agent(None), false), (CommandOrigin::User, true)] {
        // Arrange
        let (shell, tests) = shell_with_found_tests();
        let builds = shell.add_build_commands().expect("the commands can be added");
        shell.run(RUN_ALL, &[]);
        shell.context.update(|app| {
            let written = AgentChange::of_files(["App.csproj".into()]);
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| drop(Evaluations::note_writing(agent_app, written)));
            SolutionBuilds::go_on_for(app, 1, origin);
        });

        // Act
        shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() });
        if is_expected_to_run {
            play_run(&shell, &tests, &["Adds_the_price"], TestOutcome::Passed);
        }
        let is_over = has_ended(&shell);

        // Assert
        assert_eq!((builds.started.borrow().len(), is_over), (1, true), "{origin:?}: {}", shell.state(RUN_STATE));
        assert!(shell.host.try_next_start().is_none(), "{origin:?}: a host was started");
        assert_eq!(shell.last_run("message").to_string().contains("This did not run."), !is_expected_to_run, "{origin:?}: {}", shell.last_run("message"));
    }
}

/// Covers SECTX-045: Run takes a project or a source file too, and the host is asked for the tests in it only. One without tests runs nothing.
#[test]
fn run_when_a_project_or_a_file_is_given_should_ask_the_host_for_the_tests_in_it_only() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let adds = test_named(&tests, "Adds_the_price");
    let project = adds.project_path.to_string_lossy().into_owned();
    let of_the_project: Vec<&TestItem> = tests.iter().filter(|test| test.project_path == adds.project_path).collect();
    let mut expected: Vec<String> = of_the_project.iter().map(|test| test.identifier.clone()).collect();
    expected.sort();

    // Act
    let by_project = shell.run(RUN, &[("project", &project)]);
    let (mut process, request) = shell.next_host();
    process.send(&run_started(u32::try_from(expected.len()).unwrap_or(u32::MAX))).expect("the host is listened to");
    let all = of_the_project.iter().map(|test| result_of(test, TestOutcome::Passed, None)).collect();
    process.send(&results(&[], all)).expect("the host is listened to");
    process.send(&run_ended(TestRequestOutcome::Completed)).expect("the host is listened to");
    let is_over = has_ended(&shell);
    shell.run(RUN, &[("file", "/no/such/File.cs")]);
    let is_nothing_run = has_ended(&shell);

    // Assert
    assert_eq!(by_project, CommandOutcome::Started { operation: 1 });
    assert_eq!(run_request(&request).and_then(asked_identifiers), Some(expected));
    assert!(is_over && is_nothing_run, "{}", shell.state(RUN_STATE));
}
