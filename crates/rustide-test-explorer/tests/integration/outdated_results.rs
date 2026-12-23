//! Integration tests for the results that a build leaves outdated (TESTEXP-025): what the build before a run does to the results of the tests of the project
//! that the run does not cover, and what any other build does to the results of the projects that it built again.

use std::path::PathBuf;

use rustide_commands::CommandOutcome;
use rustide_host_protocol::TestOutcome;
use rustide_test_explorer::{
    TestItem, TestState,
    fixtures::{TestItemFixture, TestItemOverrides},
};
use rustide_testkit::Override;
use rustide_user_interface::SolutionBuildEvent;
use serde_json::{Value, json};

use crate::{
    running_tests::{play_run, shell_with_found_tests},
    test_explorer_shell::{PROJECT, TestExplorerShell, report_of, sample_tests},
};

/// The full name of the one test that the second run covers.
const ADDS_THE_PRICE: &str = "Shop.Tests.Orders.CartTests.Adds_the_price";

/// The project file of the tests of [`mail_tests`].
const MAIL_PROJECT: &str = "/shop/Shop.Mail.Tests/Shop.Mail.Tests.csproj";

/// The names of the tests of [`mail_tests`].
const MAIL_TESTS: [&str; 2] = ["Keeps_the_address", "Sends_a_mail"];

/// Returns the tests of a second project, [`MAIL_PROJECT`]: those that [`MAIL_TESTS`] names, of one class.
fn mail_tests() -> Vec<TestItem> {
    let mut fixture = TestItemFixture::default();
    let test_named = |name: &str| {
        fixture.create_with(TestItemOverrides {
            project_path: Override::Fixed(PathBuf::from(MAIL_PROJECT)),
            target_framework: Override::Fixed("net11.0".to_owned()),
            identifier: Override::Fixed(format!("mail-{name}")),
            namespace_name: Override::Fixed(Some("Shop.Mail".to_owned())),
            class_name: Override::Fixed(Some("MailTests".to_owned())),
            method_name: Override::Fixed(Some(name.to_owned())),
            name: Override::Fixed(name.to_owned()),
            ..TestItemOverrides::default()
        })
    };
    MAIL_TESTS.map(test_named).to_vec()
}

/// Returns a shell whose list shows the tests of two projects, those of [`sample_tests`] and those of [`mail_tests`], which have all passed, and the names
/// of these tests.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
fn shell_with_passed_tests_of_two_projects() -> (TestExplorerShell, Vec<String>) {
    let tests: Vec<TestItem> = sample_tests().into_iter().chain(mail_tests()).collect();
    let names: Vec<String> = tests.iter().map(|test| test.name.clone()).collect();
    let shell = TestExplorerShell::with_tests(tests.clone()).expect("the shell can be set up");
    shell.report(names.iter().map(|name| report_of(&tests, name, TestState::Passed, 1_000, None)).collect());
    (shell, names)
}

/// Returns how the build `number` ends when it has built the projects at `rebuilt` again.
fn ended_build(number: u64, has_succeeded: bool, rebuilt: &[&str]) -> SolutionBuildEvent {
    SolutionBuildEvent::Ended { number, has_succeeded, rebuilt_project_paths: rebuilt.iter().map(PathBuf::from).collect() }
}

/// Returns the names of the rows of `shell` that are among `names` and whose results are outdated, sorted.
fn outdated_among(shell: &TestExplorerShell, names: &[String]) -> Vec<String> {
    let is_outdated = |(name, value): (String, Value)| (value == json!(true) && names.contains(&name)).then_some(name);
    let mut outdated: Vec<String> = shell.fields("isOutdated").into_iter().filter_map(is_outdated).collect();
    outdated.sort();
    outdated
}

/// Covers TESTEXP-025: when a run has built the project again, the results of its tests that are not from this run are outdated, stay so after the run and
/// keep their state.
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
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: [PathBuf::from(PROJECT)].into() });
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

/// Covers TESTEXP-025: when the build of a run left the project as it was, the results of the tests that the run does not cover stay as they are, and the
/// run brings a new result for its own test.
#[test]
fn run_when_its_build_built_no_project_again_should_leave_the_results_of_the_other_tests_as_they_are() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let names: Vec<String> = tests.iter().map(|test| test.name.clone()).collect();
    let all: Vec<&str> = names.iter().map(String::as_str).collect();
    let first = shell.run("test.run-all", &[]);
    play_run(&shell, &tests, &all, TestOutcome::Passed);
    let builds = shell.add_build_commands().expect("the commands can be added");

    // Act
    let second = shell.run("test.run", &[("fullNames", ADDS_THE_PRICE)]);
    shell.report_build(ended_build(1, true, &[]));
    play_run(&shell, &tests, &["Adds_the_price"], TestOutcome::Failed);

    // Assert
    assert!(matches!(first, CommandOutcome::Started { .. }) && matches!(second, CommandOutcome::Started { .. }), "{first:?}, {second:?}");
    assert_eq!(*builds.started.borrow(), [1], "the second run built the solution");
    assert_eq!(outdated_among(&shell, &names), Vec::<String>::new());
    assert_eq!(shell.row("Adds_the_price").get("state"), Some(&json!("failed")), "the run brought a new result");
}

/// Covers TESTEXP-025 and TESTEXP-032: a build that nobody ran tests for makes the results of the projects outdated that it built again, and only those,
/// whether it went on to succeed or failed later. The results keep their state, and a group whose results are all outdated is outdated too.
#[test]
fn build_when_it_built_one_of_two_projects_again_should_make_only_the_results_of_that_project_outdated() {
    for has_succeeded in [true, false] {
        // Arrange
        let (shell, names) = shell_with_passed_tests_of_two_projects();
        let outdated_before = outdated_among(&shell, &names);

        // Act
        shell.report_build(ended_build(7, has_succeeded, &[MAIL_PROJECT, "/shop/Shop.Web/Shop.Web.csproj"]));

        // Assert
        assert_eq!(outdated_before, Vec::<String>::new(), "case: {has_succeeded}");
        assert_eq!(outdated_among(&shell, &names), MAIL_TESTS.map(str::to_owned), "case: {has_succeeded}");
        let states = shell.fields("state");
        assert!(states.iter().all(|(_, state)| *state == json!("passed")), "case: {has_succeeded}: an outdated result keeps its state: {states:?}");
        let projects = [shell.row("Shop.Mail.Tests (2)"), shell.row("Shop.Tests (5)")].map(|row| row.get("isOutdated").cloned());
        assert_eq!(projects, [Some(json!(true)), Some(json!(false))], "case: {has_succeeded}");
    }
}

/// Covers TESTEXP-025: a build that built no project again, because all were up to date or because it could not begin, makes no result outdated.
#[test]
fn build_when_it_built_no_project_again_should_leave_every_result_as_it_is() {
    // Arrange
    let (shell, names) = shell_with_passed_tests_of_two_projects();

    // Act
    shell.report_build(ended_build(1, true, &[]));
    shell.report_build(ended_build(2, false, &[]));

    // Assert
    let shown = shell.names();
    assert!(names.iter().all(|name| shown.contains(name)), "the tests of both projects are listed: {shown:?}");
    assert_eq!(outdated_among(&shell, &names), Vec::<String>::new());
}
