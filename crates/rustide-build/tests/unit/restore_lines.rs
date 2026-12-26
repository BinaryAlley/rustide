//! Unit tests for what Rustide says about a restore (RESTORE-011, RESTORE-014).

use std::{path::PathBuf, time::Duration};

use crate::{
    build_state::BuildState,
    ended_build::{EndedBuild, ProjectCounts},
    failed_project::FailedProject,
    restore_lines::{failure_text, restore_ended, restore_started},
};

#[test]
fn restore_started_when_called_should_name_the_solution() {
    // Act
    let line = restore_started("Shop");

    // Assert
    assert_eq!(line, "Restoring the packages of Shop");
}

#[test]
fn restore_ended_when_called_should_say_how_and_after_how_long() {
    let cases = [
        (BuildState::Succeeded, "=== Restore finished in 1.5 seconds ==="),
        (BuildState::Cancelled, "=== Restore cancelled after 1.5 seconds ==="),
        (BuildState::Failed, "=== Restore failed after 1.5 seconds ==="),
    ];
    for (state, expected) in cases {
        // Arrange
        let ended = EndedBuild { state, duration: Duration::from_millis(1_500), projects: ProjectCounts::default(), error_count: 0, warning_count: 0 };

        // Act
        let line = restore_ended(&ended);

        // Assert
        assert_eq!(line, expected);
    }
}

#[test]
fn failure_text_when_projects_failed_should_name_one_and_count_several() {
    let failed = |name: &str| FailedProject { path: PathBuf::from(name).join(format!("{name}.csproj")), reasons: Vec::new() };
    let cases = [
        (Vec::new(), "The packages could not be restored."),
        (vec![failed("Shop.Web")], "The packages of Shop.Web could not be restored."),
        (vec![failed("Shop.Web"), failed("Shop.Core")], "The packages of 2 projects could not be restored."),
    ];
    for (projects, expected) in cases {
        // Act
        let text = failure_text(&projects);

        // Assert
        assert_eq!(text, expected);
    }
}
