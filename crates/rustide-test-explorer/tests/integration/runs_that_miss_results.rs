//! Integration tests for runs whose host does not deliver what it owes (TESTEXP-036, TESTEXP-039, TESTEXP-125 and TESTEXP-130), and for the tests that a run's
//! build brought (TESTEXP-010).

use std::path::PathBuf;

use rustide_commands::CommandOutcome;
use rustide_host_protocol::{TestOutcome, TestRequestOutcome};
use rustide_user_interface::SolutionBuildEvent;
use serde_json::json;

use crate::{
    running_tests::{has_ended, play_run, shell_with_found_tests},
    test_explorer_shell::{PROJECT, RUN_STATE},
    test_host::{discovered, result_of, results, run_ended, run_request, run_started, test_named},
};

/// Runs all tests.
const RUN_ALL: &str = "test.run-all";

/// Covers TESTEXP-125, TESTEXP-036 and AGENTS.md rule 30: a host that calls a run of five tests complete after the result of one has not run the other four,
/// so the run does not read as one in which nothing failed. This fails: the run counts as finished with one test that passed and none that failed.
#[test]
fn run_all_when_the_host_completes_the_run_without_every_result_should_not_read_as_a_success() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let adds = test_named(&tests, "Adds_the_price");
    let outcome = shell.run(RUN_ALL, &[]);
    let (mut process, _) = shell.next_host();

    // Act
    process.send(&run_started(5)).expect("the host is listened to");
    process.send(&results(&[], vec![result_of(adds, TestOutcome::Passed, None)])).expect("the host is listened to");
    process.send(&run_ended(TestRequestOutcome::Completed)).expect("the host is listened to");
    let is_over = has_ended(&shell);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }) && is_over, "{outcome:?}: {}", shell.state(RUN_STATE));
    let reads_as_success = shell.last_run("ending") == json!("finished") && shell.last_run("failedCount") == json!(0);
    assert!(!reads_as_success, "{}", shell.window_state("statusLine"));
}

/// Covers TESTEXP-039 and TESTEXP-036: when the host ends while it still looks for the tests of the run, the run is broken off, and its tests, which have no
/// result yet, have failed with a message that says so. This fails: the tests stay as if they had never been asked for.
#[test]
fn run_all_when_the_host_ends_before_the_tests_begin_should_fail_the_tests_of_the_run() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let outcome = shell.run(RUN_ALL, &[]);
    let (mut process, _) = shell.next_host();
    process.send(&discovered(&tests, true)).expect("the host is listened to");
    let has_found = shell.wait_until(|waiting| waiting.run_state("foundCount") == json!(5));

    // Act
    process.exit();
    let is_over = has_ended(&shell);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }) && has_found && is_over, "{outcome:?}: {}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("brokenOff"));
    let states = tests.iter().map(|test| (test.name.as_str(), shell.row(&test.name).get("state").cloned().unwrap_or_default()));
    let not_failed: Vec<_> = states.filter(|(_, state)| *state != json!("failed")).collect();
    assert!(not_failed.is_empty(), "{not_failed:?}");
}

/// Covers TESTEXP-010: after each build the tests of all test projects are found, also after the build of a run of one test, which built another test project
/// again too. This fails: only the project of the chosen test is looked at, so a test written in another one stays unknown until the next build.
#[test]
fn run_when_its_build_built_another_test_project_should_find_the_tests_of_that_one_too() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    shell.add_build_commands().expect("the commands can be added");
    let rebuilt = [PathBuf::from(PROJECT), PathBuf::from("/shop/Shop.Mail.Tests/Shop.Mail.Tests.csproj")];

    // Act
    let outcome = shell.run("test.run", &[("fullNames", "Shop.Tests.Orders.CartTests.Adds_the_price")]);
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: rebuilt.into() });
    let asked = play_run(&shell, &tests, &["Adds_the_price"], TestOutcome::Passed);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let looks_everywhere_in_the_run = run_request(&asked).is_some_and(|request| request.projects.is_none());
    let looks_everywhere_afterwards = shell.run_state("isFinding") == json!(true);
    assert!(looks_everywhere_in_the_run || looks_everywhere_afterwards, "nobody looks at the other project: {asked:?}");
}

/// Covers TESTEXP-130 and TESTEXP-039: what the host of a cancelled run still says is nothing for the run that follows it at once, although both hosts name the
/// same request and the same tests.
#[test]
fn run_all_when_the_host_of_the_cancelled_run_still_speaks_should_take_only_what_its_own_host_says() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    shell.run(RUN_ALL, &[]);
    let (mut earlier, _) = shell.next_host();
    earlier.send(&run_started(5)).expect("the host is listened to");
    let is_running = shell.wait_until(|waiting| waiting.run_state("phase") == json!("running"));
    shell.run("test.cancel", &[]);
    let is_first_over = has_ended(&shell);

    // Act
    let second = shell.run(RUN_ALL, &[]);
    let all_failed = tests.iter().map(|test| result_of(test, TestOutcome::Failed, None)).collect();
    // The process may be gone by now, and then nobody hears it.
    drop(earlier.send(&results(&[], all_failed)));
    drop(earlier.send(&run_ended(TestRequestOutcome::Completed)));
    let names: Vec<&str> = tests.iter().map(|test| test.name.as_str()).collect();
    play_run(&shell, &tests, &names, TestOutcome::Passed);

    // Assert
    assert!(is_running && is_first_over, "{}", shell.state(RUN_STATE));
    assert_eq!(second, CommandOutcome::Started { operation: 2 });
    let counts = ["number", "passedCount", "failedCount"].map(|field| shell.last_run(field));
    assert_eq!(counts, [json!(2), json!(5), json!(0)]);
}
