//! Integration tests for runs that their host calls complete although tests are left over: tests without a result (TESTEXP-036, TESTEXP-125) and chosen tests
//! that could not be run (TESTEXP-128).

use rustide_host_protocol::{MessageFromHost, RunTestsResponse, TestOutcome, TestRequestOutcome};
use rustide_test_explorer::TestItem;
use serde_json::{Value, json};

use crate::{
    running_tests::{has_ended, shell_with_found_tests},
    test_explorer_shell::{PROJECT, RUN_STATE, TestExplorerShell},
    test_host::{REQUEST, discovered, result_of, results, run_ended, run_started, test_named},
};

/// Runs all tests.
const RUN_ALL: &str = "test.run-all";

/// Returns the message that calls a run complete of whose chosen tests `missing_test_count` are gone and whose projects at `not_built` are not built.
fn completed_without(missing_test_count: u32, not_built: &[&str]) -> MessageFromHost {
    MessageFromHost::RunTestsResponse(RunTestsResponse {
        request_id: REQUEST,
        outcome: TestRequestOutcome::Completed,
        missing_test_count,
        not_built_project_paths: not_built.iter().map(|path| (*path).to_owned()).collect(),
        duration_milliseconds: 40,
    })
}

/// Plays the host of the run that `shell` has started: it says each of `said`. Then waits for the end of the run.
///
/// # Panics
///
/// Panics when the host is not listened to or the run does not end in time, which makes the test fail.
#[expect(clippy::expect_used, reason = "a host that is not listened to must fail the test that plays it")]
fn play(shell: &TestExplorerShell, said: &[MessageFromHost]) {
    let (mut process, _) = shell.next_host();
    for message in said {
        process.send(message).expect("the host is listened to");
    }
    assert!(has_ended(shell), "{}", shell.state(RUN_STATE));
}

/// Returns the status line of the window of `shell`.
fn status_line(shell: &TestExplorerShell) -> String {
    shell.window_state("statusLine").as_str().unwrap_or_default().to_owned()
}

/// Returns the fields of the last run of `shell` that say what it left out.
fn left_out(shell: &TestExplorerShell) -> [Value; 4] {
    ["noResultCount", "missingCount", "notBuiltCount", "notBuiltProjectCount"].map(|field| shell.last_run(field))
}

/// Returns the names of all `tests` with their states in the list of `shell`.
fn states(shell: &TestExplorerShell, tests: &[TestItem]) -> Vec<Value> {
    tests.iter().map(|test| shell.row(&test.name).get("state").cloned().unwrap_or_default()).collect()
}

/// Covers TESTEXP-036, TESTEXP-125 and TESTEXP-004: the tests that the host gave no result have failed with a message that says so, and the status line and
/// the output say how many they are.
#[test]
fn run_all_when_the_host_gives_no_result_for_some_tests_should_fail_those_and_say_how_many_they_are() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let adds = test_named(&tests, "Adds_the_price");
    shell.run(RUN_ALL, &[]);

    // Act
    play(&shell, &[run_started(5), results(&[], vec![result_of(adds, TestOutcome::Passed, None)]), run_ended(TestRequestOutcome::Completed)]);

    // Assert
    assert_eq!((shell.last_run("ending"), shell.last_run("failedCount"), shell.last_run("passedCount")), (json!("incomplete"), json!(4), json!(1)));
    assert_eq!(left_out(&shell), [json!(4), json!(0), json!(0), json!(0)]);
    assert_eq!(status_line(&shell), "Incomplete: no result came for 4 of 5 tests (1 passed, 4 failed, 0 skipped)");
    assert_eq!(shell.output_lines().last(), Some(&status_line(&shell)));
    assert_eq!(shell.row("Adds_the_price").get("state"), Some(&json!("passed")));
    let row = shell.row("Removes_an_item");
    assert_eq!(row.get("state"), Some(&json!("failed")));
    assert!(row.get("message").and_then(Value::as_str).is_some_and(|message| message.contains("result") && !message.contains("process")), "{row}");
    assert_eq!(shell.build_hold(), None);
}

/// Covers TESTEXP-036: a host that calls a run complete before it said that the run begins has given no test a result.
#[test]
fn run_all_when_the_host_completes_the_run_before_it_began_should_fail_all_tests() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    shell.run(RUN_ALL, &[]);

    // Act
    play(&shell, &[run_ended(TestRequestOutcome::Completed)]);

    // Assert
    assert_eq!((shell.last_run("ending"), shell.last_run("noResultCount")), (json!("incomplete"), json!(5)));
    assert!(states(&shell, &tests).iter().all(|state| *state == json!("failed")), "{:?}", states(&shell, &tests));
}

/// Covers TESTEXP-036: tests that the host said it runs and that the list does not know count too when they have no result.
#[test]
fn run_all_when_the_host_counts_more_tests_than_it_gives_results_for_should_not_read_as_finished() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let all = tests.iter().map(|test| result_of(test, TestOutcome::Passed, None)).collect();
    shell.run(RUN_ALL, &[]);

    // Act
    play(&shell, &[run_started(8), results(&[], all), run_ended(TestRequestOutcome::Completed)]);

    // Assert
    assert_eq!((shell.last_run("ending"), shell.last_run("noResultCount")), (json!("incomplete"), json!(3)));
    assert!(status_line(&shell).contains("3 of 8 tests"), "{}", status_line(&shell));
}

/// Covers TESTEXP-128 and TESTEXP-004: when one of the two chosen tests is gone, the other runs, and the status line says after its numbers that one was
/// not run and why.
#[test]
fn run_when_a_chosen_test_is_gone_should_say_that_it_was_not_run() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let adds = test_named(&tests, "Adds_the_price");
    let left: Vec<TestItem> = tests.iter().filter(|test| test.name != "Removes_an_item").cloned().collect();
    shell.run("test.run", &[("fullNames", "Shop.Tests.Orders.CartTests.Adds_the_price\nShop.Tests.Orders.CartTests.Removes_an_item")]);

    // Act
    play(&shell, &[discovered(&left, true), run_started(1), results(&[], vec![result_of(adds, TestOutcome::Passed, None)]), completed_without(1, &[])]);

    // Assert
    assert_eq!((shell.last_run("ending"), shell.last_run("failedCount"), shell.last_run("passedCount")), (json!("incomplete"), json!(0), json!(1)));
    assert_eq!(left_out(&shell), [json!(0), json!(1), json!(0), json!(0)]);
    let line = status_line(&shell);
    assert!(line.starts_with("Finished: 1 test in ") && line.contains(". 1 test was not run") && line.contains("found"), "{line}");
}

/// Covers TESTEXP-128 and TESTEXP-004: when all chosen tests are gone, the status line says that no tests were run and why.
#[test]
fn run_when_all_chosen_tests_are_gone_should_say_that_no_tests_were_run() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let left: Vec<TestItem> = tests.iter().filter(|test| test.name != "Removes_an_item").cloned().collect();
    shell.run("test.run", &[("fullNames", "Shop.Tests.Orders.CartTests.Removes_an_item")]);

    // Act
    play(&shell, &[discovered(&left, true), run_started(0), completed_without(1, &[])]);

    // Assert
    let line = status_line(&shell);
    assert!(line.starts_with("No tests were run") && line.contains("found"), "{line}");
    assert_eq!((shell.last_run("ending"), shell.last_run("finishedCount")), (json!("incomplete"), json!(0)));
}

/// Covers TESTEXP-128: tests whose project is not built, chosen or among all, have not failed. They stay in the list as they were, and the status line says
/// why they were not run.
#[test]
fn run_when_the_project_is_not_built_should_leave_its_tests_as_they_were_and_say_why() {
    for (command, arguments, missing_count, not_run_count) in
        [("test.run", Some(("fullNames", "Shop.Tests.Orders.CartTests.Adds_the_price")), 1, 1), (RUN_ALL, None, 0, 5)]
    {
        // Arrange
        let (shell, tests) = shell_with_found_tests();
        shell.run(command, arguments.as_slice());

        // Act
        play(&shell, &[run_started(0), completed_without(missing_count, &[PROJECT])]);

        // Assert
        assert_eq!(left_out(&shell), [json!(0), json!(0), json!(not_run_count), json!(0)], "case: {command}");
        assert!(states(&shell, &tests).iter().all(|state| *state == json!("notRun")), "case: {command}: {:?}", states(&shell, &tests));
        assert_eq!(status_line(&shell), "No tests were run, because their project is not built.", "case: {command}");
    }
}

/// Covers TESTEXP-128: a project that is not built and of whose tests the list knows none is counted itself.
#[test]
fn run_all_when_a_project_without_known_tests_is_not_built_should_count_the_project() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let all = tests.iter().map(|test| result_of(test, TestOutcome::Passed, None)).collect();
    shell.run(RUN_ALL, &[]);

    // Act
    play(&shell, &[run_started(5), results(&[], all), completed_without(0, &["/shop/Shop.Mail.Tests/Shop.Mail.Tests.csproj"])]);

    // Assert
    assert_eq!(left_out(&shell), [json!(0), json!(0), json!(0), json!(1)]);
    let line = status_line(&shell);
    assert!(line.starts_with("Finished: 5 tests in ") && line.contains("1 project"), "{line}");
}

/// Covers TESTEXP-039 and TESTEXP-036: when the host of a run of some tests ends while it still finds them, those have failed with a message that says that the
/// process ended, and the others stay as they were.
#[test]
fn run_when_the_host_ends_while_it_finds_the_tests_should_fail_only_the_tests_of_the_run() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    shell.run("test.run", &[("fullNames", "Shop.Tests.Orders.CartTests.Adds_the_price")]);
    let (process, _) = shell.next_host();

    // Act
    process.exit();
    let is_over = has_ended(&shell);

    // Assert
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!((shell.last_run("ending"), shell.last_run("failedCount")), (json!("brokenOff"), json!(1)));
    let failed: Vec<&str> = tests.iter().filter(|test| shell.row(&test.name).get("state") == Some(&json!("failed"))).map(|test| test.name.as_str()).collect();
    assert_eq!(failed, ["Adds_the_price"]);
    let row = shell.row("Adds_the_price");
    assert!(row.get("message").and_then(Value::as_str).is_some_and(|message| message.contains("process ended")), "{row}");
    assert!(status_line(&shell).starts_with("The test process stopped"), "{}", status_line(&shell));
}

/// Covers TESTEXP-039: when the host of a run cannot be started, nothing of the tests was tried, so they stay as they were, and the status line says why.
#[test]
fn run_all_when_the_host_cannot_be_started_should_leave_the_tests_as_they_were() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    shell.host.fail_next_starts(1);

    // Act
    shell.run(RUN_ALL, &[]);
    let is_over = has_ended(&shell);

    // Assert
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("brokenOff"));
    assert!(states(&shell, &tests).iter().all(|state| *state == json!("notRun")), "{:?}", states(&shell, &tests));
    assert!(status_line(&shell).starts_with("The test process could not be started"), "{}", status_line(&shell));
}
