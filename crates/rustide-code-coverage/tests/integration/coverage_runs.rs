//! Integration tests for [`rustide_code_coverage::register_code_coverage`]: taking coverage in runs of tests, the marks, the commands and the states.

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_user_interface::{Setting, SettingsRegistry, SolutionBuilds, SolutionService, TestRunEnding};
use serde_json::json;

use crate::coverage_shell::{CART, CoverageShell};

/// The state of the results.
const RESULTS: &str = "code-coverage.results";

/// The lines of the source file with their kinds, as they were tested.
fn tested_lines() -> Vec<(u64, String)> {
    vec![(5, "covered".to_owned()), (6, "uncovered".to_owned())]
}

/// Covers COVERAGE-001, COVERAGE-006, COVERAGE-120, COVERAGE-121: a run gives its results when it has ended, also for a file that is not open.
#[test]
fn run_when_it_has_ended_should_give_the_classes_and_the_lines() {
    // Arrange
    let shell = CoverageShell::new();
    let collectors = shell.begin_run(1);
    let during = shell.state(RESULTS);

    // Act
    shell.end_run(
        1,
        TestRunEnding::Completed,
        collectors.first().map(|collector| (collector, shell.results())).as_ref().map(|(left, text)| (*left, text.as_str())),
    );

    // Assert
    assert_eq!((&during["isRunning"], &during["classCount"]), (&json!(true), &json!(0)));
    let state = shell.state(RESULTS);
    assert_eq!((&state["isRunning"], &state["testCount"], &state["noCoverageReason"]), (&json!(false), &json!(1), &json!(null)));
    let class = &state["classes"][0];
    assert_eq!((&class["assembly"], &class["namespace"], &class["name"]), (&json!("Shop.Tests"), &json!("Shop.Tests"), &json!("Shop.Tests.Cart")));
    assert_eq!((&class["numbers"]["coveredLines"], &class["numbers"]["uncoveredLines"], &class["numbers"]["totalLines"]), (&json!(1), &json!(1), &json!(8)));
    shell.run("code-coverage.choose-file", &[("path", &shell.source().to_string_lossy())]);
    assert_eq!(shell.lines(), tested_lines());
}

/// Covers COVERAGE-011: a build that is started while Rustide puts back what earlier runs left waits and is not refused, and does not wait any longer after
/// that.
#[test]
fn register_code_coverage_when_rustide_starts_should_let_builds_wait_until_files_are_put_back() {
    // Act
    let shell = CoverageShell::new();

    // Assert
    let (held, delayed) = shell.context.read(|app| (SolutionBuilds::held_for(app), SolutionBuilds::delayed_for(app)));
    assert!(shell.delay_at_start.is_some());
    assert_eq!((held, delayed), (None, None));
}

/// Covers COVERAGE-013, COVERAGE-082: nothing of a run stays on the disk.
#[test]
fn run_when_it_has_ended_should_leave_no_folder() {
    // Arrange
    let shell = CoverageShell::new();

    // Act
    shell.run_tests(1);

    // Assert
    assert_eq!(fs::read_dir(shell.files.path("runs")).map(Iterator::count).ok(), Some(0));
}

/// Covers COVERAGE-006, COVERAGE-091: a run that was cancelled changes nothing and says that it gave no coverage.
#[test]
fn run_when_it_is_cancelled_should_keep_the_results_and_say_why() {
    // Arrange
    let shell = CoverageShell::new();
    shell.run_tests(1);
    let before = shell.state(RESULTS)["classes"].clone();
    shell.begin_run(2);

    // Act
    shell.end_run(2, TestRunEnding::Cancelled, None);

    // Assert
    let state = shell.state(RESULTS);
    assert_eq!(state["classes"], before);
    assert!(state["noCoverageReason"].is_string());
}

/// Covers COVERAGE-004: while coverage is off, no collector takes part, and the results stay.
#[test]
fn run_when_coverage_is_off_should_have_no_collector_and_keep_the_results() {
    // Arrange
    let shell = CoverageShell::new();
    shell.run_tests(1);
    let enabled = Setting { name: "code-coverage.enabled", default: true, description: "" };
    shell.context.update(|app| SettingsRegistry::set(app, &enabled, false));

    // Act
    let collectors = shell.begin_run(2);
    shell.end_run(2, TestRunEnding::Completed, None);

    // Assert
    let state = shell.state(RESULTS);
    assert_eq!(collectors, [] as [rustide_host_protocol::TestCollector; 0]);
    assert_eq!((&state["isEnabled"], &state["classCount"], &state["noCoverageReason"]), (&json!(false), &json!(1), &json!(null)));
}

/// Covers COVERAGE-023, COVERAGE-040: the lines of an open document follow its text, and a changed line has none until the change is undone.
#[test]
fn edit_when_a_document_has_results_should_move_the_lines_and_drop_changed_ones() {
    // Arrange
    let shell = CoverageShell::new();
    shell.run_tests(1);
    shell.run("file.open-file", &[("path", &shell.source().to_string_lossy())]);
    let at_first = shell.lines();

    // Act
    shell.run("editor.insert-text", &[("text", "// new\n")]);
    let moved = shell.lines();
    shell.run("edit.undo", &[]);
    let undone = shell.lines();

    // Assert
    assert_eq!(at_first, tested_lines());
    assert_eq!(moved.iter().map(|(line, _)| *line).collect::<Vec<_>>(), [6, 7]);
    assert_eq!(undone, tested_lines());
}

/// Covers COVERAGE-041: a file that was written after the run has no lines, and its class says so.
#[test]
fn open_when_the_file_was_changed_since_the_run_should_have_no_lines() {
    // Arrange
    let shell = CoverageShell::new();
    shell.run_tests(1);
    let source = fs::File::options().write(true).open(shell.source()).expect("the source file is there");
    source.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60)).expect("the time is set");
    drop(source);

    // Act
    shell.run("file.open-file", &[("path", &shell.source().to_string_lossy())]);

    // Assert
    assert_eq!(shell.lines(), []);
    assert_eq!(shell.state(RESULTS)["classes"][0]["isFileChanged"], json!(true));
}

/// Covers COVERAGE-026, COVERAGE-123: clearing removes the results, is refused without any, and needs a permission for an agent.
#[test]
fn clear_when_there_are_results_should_remove_them() {
    // Arrange
    let shell = CoverageShell::new();
    let without_results = shell.run("code-coverage.clear", &[]);
    shell.run_tests(1);

    // Act
    let refused = shell.run_as_agent(&[], "code-coverage.clear");
    let count_after_refusal = shell.state(RESULTS)["classCount"].clone();
    let allowed = shell.run_as_agent(&["Discard Unsaved Work"], "code-coverage.clear");

    // Assert
    assert_ne!(without_results, CommandOutcome::Completed);
    assert_ne!(refused, CommandOutcome::Completed);
    assert_eq!((count_after_refusal, allowed), (json!(1), CommandOutcome::Completed));
    assert_eq!(shell.state(RESULTS)["classCount"], json!(0));
}

/// Covers COVERAGE-025: the command switches the marks and forgets no results.
#[test]
fn toggle_marks_when_it_runs_twice_should_be_as_before() {
    // Arrange
    let shell = CoverageShell::new();
    shell.run_tests(1);

    // Act
    shell.run("code-coverage.toggle-marks", &[]);
    let off = shell.state(RESULTS);
    shell.run("code-coverage.toggle-marks", &[]);
    let on = shell.state(RESULTS);

    // Assert
    assert_eq!((&off["areMarksShown"], &off["classCount"]), (&json!(false), &json!(1)));
    assert_eq!(on["areMarksShown"], json!(true));
}

/// Covers COVERAGE-009: closing the solution forgets the results.
#[test]
fn close_when_there_are_results_should_forget_them() {
    // Arrange
    let shell = CoverageShell::new();
    shell.run_tests(1);

    // Act
    shell.context.update(|app| shell.solution.update(app, SolutionService::close));
    shell.context.run_until_parked();

    // Assert
    assert_eq!(shell.state(RESULTS)["classCount"], json!(0));
    assert_eq!(shell.source().exists().then_some(CART.lines().count()), Some(8));
}
