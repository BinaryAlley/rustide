//! Integration tests for runs whose host says something untrue about how they ended (TESTEXP-034, TESTEXP-036, TESTEXP-128).

use rustide_host_protocol::{MessageFromHost, RunTestsResponse, TestOutcome, TestRequestOutcome};
use rustide_test_explorer::TestExplorerOptions;
use rustide_workspace::{HostLaunchOptions, fixtures::FakeLanguageHost};
use serde_json::json;

use crate::{
    running_tests::{has_ended, shell_with_found_tests},
    test_explorer_shell::{RUN_STATE, TestExplorerShell, sample_tests},
    test_host::{REQUEST, result_of, results, run_ended, run_started, test_named},
};

/// Covers TESTEXP-034, TESTEXP-036 and TESTEXP-125: after Cancel no test owes a result, so a test without one keeps what it had, also when the host answers
/// that the run is complete. This fails: the tests that Cancel stopped are shown as failed because no result came, and the run as incomplete.
#[test]
fn cancel_when_the_host_calls_the_run_complete_should_leave_the_unfinished_tests_as_they_were() {
    // Arrange
    let host = FakeLanguageHost::default();
    // The usual limit of Cancel leaves the host the time to answer.
    let options = TestExplorerOptions::with_connection(host.connector());
    let no_language_host = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
    let mut shell = TestExplorerShell::with_options(host, options, no_language_host).expect("the shell can be set up");
    let tests = sample_tests();
    shell.open_solution_with(&tests);
    shell.run("test.run-all", &[]);
    let (mut process, _) = shell.next_host();
    process.send(&run_started(5)).expect("the host is listened to");
    process.send(&results(&[], vec![result_of(test_named(&tests, "Adds_the_price"), TestOutcome::Passed, None)])).expect("the host is listened to");
    let has_one = shell.wait_until(|waiting| waiting.run_state("finishedCount") == json!(1));

    // Act
    shell.run("test.cancel", &[]);
    process.send(&run_ended(TestRequestOutcome::Completed)).expect("the host is listened to");
    let is_over = has_ended(&shell);

    // Assert
    assert!(has_one && is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(shell.row("Adds_the_price").get("state"), Some(&json!("passed")));
    assert_eq!(shell.row("Removes_an_item").get("state"), Some(&json!("notRun")), "{}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("cancelled"));
}

/// Covers TESTEXP-036 and TESTEXP-128: every chosen test without a result is counted, as one that is gone or as one that no result came for. This fails: a host
/// that names no test and says that one is gone leaves both chosen tests without a result, and only one of them is counted.
#[test]
fn run_when_the_host_says_that_fewer_tests_are_gone_than_it_left_out_should_count_all_of_them() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    shell.run("test.run", &[("fullNames", "Shop.Tests.Orders.CartTests.Adds_the_price\nShop.Tests.Orders.CartTests.Removes_an_item")]);
    let (mut process, _) = shell.next_host();
    let one_is_gone = MessageFromHost::RunTestsResponse(RunTestsResponse {
        request_id: REQUEST,
        outcome: TestRequestOutcome::Completed,
        missing_test_count: 1,
        not_built_project_paths: Vec::new(),
        duration_milliseconds: 40,
    });

    // Act
    process.send(&run_started(0)).expect("the host is listened to");
    process.send(&one_is_gone).expect("the host is listened to");
    let is_over = has_ended(&shell);

    // Assert
    assert!(is_over, "{}", shell.state(RUN_STATE));
    let counted: u64 = ["noResultCount", "missingCount"].iter().filter_map(|field| shell.last_run(field).as_u64()).sum();
    assert_eq!(counted, 2, "{}", shell.last_run("message").as_str().unwrap_or_default());
}
