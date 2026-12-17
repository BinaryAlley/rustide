//! Integration tests for [`run_task`].

use std::ffi::OsStr;

use xtask::run_task;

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
