//! Integration tests for finding the tests again after a run whose build built projects that the run did not search (TESTEXP-010).

use std::path::PathBuf;

use rustide_host_protocol::{TestOutcome, TestOutputSeverity, TestRequestOutcome};
use rustide_user_interface::SolutionBuildEvent;
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::{Value, json};

use crate::{
    running_tests::{has_ended, play_run, shell_with_found_tests},
    test_explorer_shell::{PROJECT, RUN_STATE},
    test_host::{discover_request, finding_ended, output, result_of, results, run_ended, run_started, test_named},
};

/// The full name of a test of [`PROJECT`].
const ADDS_THE_PRICE: &str = "Shop.Tests.Orders.CartTests.Adds_the_price";

/// Another test project.
const MAIL_PROJECT: &str = "/shop/Shop.Mail.Tests/Shop.Mail.Tests.csproj";

/// Returns how the first build ends when it has built the projects at `rebuilt` again.
fn ended_build(has_succeeded: bool, rebuilt: &[PathBuf]) -> SolutionBuildEvent {
    SolutionBuildEvent::Ended { number: 1, has_succeeded, rebuilt_project_paths: rebuilt.iter().cloned().collect() }
}

/// Covers TESTEXP-010: when the build of a run failed or was cancelled after it had built a project, the tests of that project are found again once the run
/// has ended, and how the run ended is said again afterwards.
#[test]
fn run_when_its_build_ends_without_success_should_find_the_tests_of_what_was_built() {
    for (is_cancelled, ending) in [(false, "buildFailed"), (true, "cancelled")] {
        // Arrange
        let (shell, _tests) = shell_with_found_tests();
        shell.add_build_commands().expect("the commands can be added");
        shell.run("test.run-all", &[]);
        if is_cancelled {
            shell.run("test.cancel", &[]);
        }

        // Act
        shell.report_build(ended_build(false, &[PathBuf::from(PROJECT)]));
        let is_over = has_ended(&shell);
        let is_finding = shell.run_state("isFinding");
        let (mut process, request) = shell.next_host();
        process.send(&finding_ended()).expect("the host is listened to");
        let has_found = shell.wait_until(|waiting| waiting.run_state("isFinding") == json!(false));

        // Assert
        assert!(is_over && has_found, "{ending}: {}", shell.state(RUN_STATE));
        assert_eq!(is_finding, json!(true), "case: {ending}");
        assert!(discover_request(&request).is_some_and(|asked| asked.project_paths.is_none()), "{ending}: {request:?}");
        assert_eq!(shell.last_run("ending"), json!(ending));
        assert_eq!(shell.window_state("statusLine"), shell.last_run("message"));
        assert!(shell.host.try_next_start().is_none(), "{ending}: the tests are found once");
    }
}

/// Covers TESTEXP-010: when a run is cancelled while its host still finds the tests, the projects that its build built are searched after it.
#[test]
fn run_all_when_it_is_cancelled_before_its_tests_are_found_should_find_them_after_it() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();
    shell.add_build_commands().expect("the commands can be added");
    shell.run("test.run-all", &[]);
    shell.report_build(ended_build(true, &[PathBuf::from(PROJECT)]));
    let (mut process, _) = shell.next_host();

    // Act
    shell.run("test.cancel", &[]);
    process.send(&run_ended(TestRequestOutcome::Cancelled)).expect("the host is listened to");
    let is_over = has_ended(&shell);

    // Assert
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!((shell.last_run("ending"), shell.run_state("isFinding")), (json!("cancelled"), json!(true)));
}

/// Covers TESTEXP-010: what the run itself has searched is not searched again after it, and neither is a project that is known to have no tests.
#[test]
fn run_when_it_searched_every_test_project_that_was_built_should_find_nothing_after_it() {
    let library = SampleSolutionLoad::new().project_path("Sample.Library");
    for (command, arguments, rebuilt) in [
        ("test.run", Some(("fullNames", ADDS_THE_PRICE)), vec![PathBuf::from(PROJECT), library]),
        ("test.run-all", None, vec![PathBuf::from(PROJECT), PathBuf::from(MAIL_PROJECT)]),
    ] {
        // Arrange
        let (shell, tests) = shell_with_found_tests();
        shell.add_build_commands().expect("the commands can be added");
        let names: Vec<&str> = if arguments.is_some() { vec!["Adds_the_price"] } else { tests.iter().map(|test| test.name.as_str()).collect() };

        // Act
        shell.run(command, arguments.as_slice());
        shell.report_build(ended_build(true, &rebuilt));
        play_run(&shell, &tests, &names, TestOutcome::Passed);

        // Assert
        assert_eq!((shell.last_run("ending"), shell.run_state("phase")), (json!("finished"), Value::Null), "case: {command}");
        assert!(shell.host.try_next_start().is_none(), "case: {command}");
    }
}

/// Covers TESTEXP-010 and TESTEXP-004: a run that begins while tests are being found after the run before takes their place, and what they were to find is
/// found after it. The numbers of warnings and errors stay those of the run meanwhile.
#[test]
fn run_when_it_interrupts_finding_after_a_run_should_have_that_done_after_it() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    shell.add_build_commands().expect("the commands can be added");
    let adds = test_named(&tests, "Adds_the_price");
    shell.run("test.run", &[("fullNames", ADDS_THE_PRICE)]);
    shell.report_build(ended_build(true, &[PathBuf::from(PROJECT), PathBuf::from(MAIL_PROJECT)]));
    let (mut process, _) = shell.next_host();
    process.send(&output(TestOutputSeverity::Warning, "One test takes long.")).expect("the host is listened to");
    process.send(&run_started(1)).expect("the host is listened to");
    process.send(&results(&[], vec![result_of(adds, TestOutcome::Passed, None)])).expect("the host is listened to");
    process.send(&run_ended(TestRequestOutcome::Completed)).expect("the host is listened to");
    let is_first_over = has_ended(&shell);
    let after_the_first = (shell.run_state("isFinding"), shell.run_state("warningCount"));
    let _interrupted = shell.next_host();

    // Act
    shell.run("test.run", &[("fullNames", ADDS_THE_PRICE)]);
    shell.report_build(SolutionBuildEvent::Ended { number: 2, has_succeeded: true, rebuilt_project_paths: [].into() });
    play_run(&shell, &tests, &["Adds_the_price"], TestOutcome::Passed);

    // Assert
    assert!(is_first_over);
    assert_eq!(after_the_first, (json!(true), json!(1)));
    assert_eq!((shell.last_run("number"), shell.run_state("isFinding")), (json!(2), json!(true)));
}
