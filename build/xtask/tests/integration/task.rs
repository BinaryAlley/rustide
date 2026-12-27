//! Integration tests for [`run_task`] and [`run_command_line`].

use std::ffi::OsStr;

use xtask::{run_command_line, run_task};

#[test]
fn run_task_when_task_is_layers_should_pass_on_this_workspace() {
    // Arrange
    let cargo = OsStr::new(env!("CARGO"));

    // Act
    let result = run_task(Some("layers"), cargo);

    // Assert
    let report = result.expect("this workspace follows the layer table");
    assert!(report.contains("layer table"), "unexpected report: {report}");
}

#[test]
fn run_task_when_task_is_unknown_should_name_it_and_list_the_tasks() {
    // Arrange
    let cargo = OsStr::new(env!("CARGO"));

    // Act
    let result = run_task(Some("deploy"), cargo);

    // Assert
    let error = result.expect_err("an unknown task must be rejected");
    assert!(error.to_string().contains("deploy") && error.to_string().contains("layers"), "unexpected error: {error}");
}

#[test]
fn run_task_when_no_task_is_given_should_list_the_tasks() {
    // Arrange
    let cargo = OsStr::new(env!("CARGO"));

    // Act
    let result = run_task(None, cargo);

    // Assert
    let error = result.expect_err("a missing task must be rejected");
    assert!(error.to_string().contains("layers"), "unexpected error: {error}");
}

#[test]
fn run_task_when_cargo_cannot_be_started_should_fail() {
    // Arrange
    let cargo = OsStr::new("this-program-does-not-exist-anywhere");

    // Act
    let result = run_task(Some("layers"), cargo);

    // Assert
    let error = result.expect_err("a missing cargo must be reported");
    assert!(error.to_string().contains("cargo metadata"), "unexpected error: {error}");
}

/// What stands behind the name of a task is never passed over, because the task would then run although something else was asked for.
#[test]
fn run_command_line_when_a_task_has_an_argument_should_refuse_it_and_run_nothing() {
    for task_name in ["perf", "layers"] {
        // Arrange
        let arguments = [task_name, "--help"].map(str::to_owned);

        // Act
        let result = run_command_line(&arguments, OsStr::new("no-such-cargo"));

        // Assert
        let error = result.expect_err("an unknown argument must be rejected").to_string();
        assert!(["`--help`", task_name, "layers, perf"].iter().all(|part| error.contains(part)), "unexpected error: {error}");
    }
}

#[test]
fn run_command_line_when_only_a_task_is_named_should_run_it() {
    // Arrange
    let arguments = ["layers".to_owned()];

    // Act
    let result = run_command_line(&arguments, OsStr::new(env!("CARGO")));

    // Assert
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn run_command_line_when_nothing_is_named_should_list_the_tasks() {
    // Act
    let result = run_command_line(&[], OsStr::new("no-such-cargo"));

    // Assert
    let error = result.expect_err("a missing task must be rejected").to_string();
    assert!(error.contains("layers, perf"), "unexpected error: {error}");
}
