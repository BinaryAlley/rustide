//! Integration tests for the results that a run leaves outdated (TESTEXP-025): what the build before a run does to the results of the tests of the project
//! that the run does not cover.

use rustide_commands::CommandOutcome;
use rustide_host_protocol::TestOutcome;
use rustide_user_interface::SolutionBuildEvent;
use serde_json::{Value, json};

use crate::running_tests::{play_run, shell_with_found_tests};

/// The full name of the one test that the second run covers.
const ADDS_THE_PRICE: &str = "Shop.Tests.Orders.CartTests.Adds_the_price";

/// Covers TESTEXP-025: when a run has built the project again, the results of its tests that are not from this run are outdated, stay so after the run and
/// keep their state. This fails: only the tests that a run covers are ever marked, so the other results of the rebuilt project still look fresh.
#[test]
fn run_when_it_has_built_the_project_again_should_leave_the_results_of_the_other_tests_outdated() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let names: Vec<&str> = tests.iter().map(|test| test.name.as_str()).collect();
    let first = shell.run("test.run-all", &[]);
    play_run(&shell, &tests, &names, TestOutcome::Passed);
    let builds = shell.add_build_commands().expect("the commands can be added");

    // Act
    let second = shell.run("test.run", &[("fullNames", ADDS_THE_PRICE)]);
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true });
    play_run(&shell, &tests, &["Adds_the_price"], TestOutcome::Passed);

    // Assert
    assert!(matches!(first, CommandOutcome::Started { .. }) && matches!(second, CommandOutcome::Started { .. }), "{first:?}, {second:?}");
    assert_eq!(*builds.started.borrow(), [1], "the second run built the solution");
    let of_tests = |field: &str| -> Vec<(String, Value)> { shell.fields(field).into_iter().filter(|(name, _)| names.contains(&name.as_str())).collect() };
    let outdated: Vec<(String, Value)> = of_tests("isOutdated");
    let expected: Vec<(String, Value)> = outdated.iter().map(|(name, _)| (name.clone(), json!(name != "Adds_the_price"))).collect();
    assert_eq!(outdated.len(), names.len(), "{outdated:?}");
    assert_eq!(outdated, expected, "only the result of the run is not outdated");
    assert!(of_tests("state").iter().all(|(_, state)| *state == json!("passed")), "an outdated result keeps its state");
}
