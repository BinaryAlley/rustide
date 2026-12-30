//! Unit tests for what the taskbar button shows of a build (BUILD-055).

use std::time::Duration;

use rustide_host_protocol::BuildTask;
use rustide_user_interface::TaskbarProgress;

use crate::{build_state::BuildState, build_taskbar::taskbar_progress, ended_build::ProjectCounts, shown_build::ShownBuild};

/// Returns a build in `state` that has run for `milliseconds` and covers `project_count` projects, of which 2 have succeeded and `failed` have failed.
fn build(state: BuildState, milliseconds: u64, project_count: u32, failed: u32) -> ShownBuild {
    let projects = ProjectCounts { succeeded: 2, failed, ..ProjectCounts::default() };
    let duration = Duration::from_millis(milliseconds);
    ShownBuild { task: BuildTask::Build, state, duration, project_count, projects, last_started_project: None, error_count: failed, warning_count: 0 }
}

#[test]
fn taskbar_progress_when_the_amount_is_not_known_should_show_a_band_from_the_first_second_on() {
    for state in [BuildState::Running, BuildState::Cancelling] {
        for (milliseconds, expected) in [(0, None), (999, None), (1_000, Some(TaskbarProgress::WithoutShare)), (60_000, Some(TaskbarProgress::WithoutShare))] {
            // Act
            let progress = taskbar_progress(&build(state, milliseconds, 0, 0), false);

            // Assert
            assert_eq!(progress, expected, "{state:?} after {milliseconds} ms");
        }
    }
}

#[test]
fn taskbar_progress_when_the_amount_is_known_should_show_the_share_whether_the_user_sees_it_or_not() {
    for state in [BuildState::Running, BuildState::Cancelling] {
        for (failed, is_seen) in [(0, false), (0, true), (1, false), (1, true)] {
            // Act
            let progress = taskbar_progress(&build(state, 0, 12, failed), is_seen);

            // Assert
            let completed = if failed > 0 { 3 } else { 2 };
            assert_eq!(progress, Some(TaskbarProgress::Share { completed, total: 12, has_failed: failed > 0 }), "{state:?}, seen: {is_seen}");
        }
    }
}

#[test]
fn taskbar_progress_when_a_build_has_ended_should_show_only_a_failure_that_nobody_saw() {
    // Arrange
    let full = |total| Some(TaskbarProgress::Share { completed: total, total, has_failed: true });
    let cases = [
        (BuildState::Succeeded, 12, false, None),
        (BuildState::Cancelled, 12, false, None),
        (BuildState::NotStarted, 0, false, None),
        (BuildState::Failed, 12, true, None),
        (BuildState::Failed, 12, false, full(12)),
        (BuildState::Failed, 0, false, full(1)),
    ];

    for (state, project_count, is_seen, expected) in cases {
        // Act
        let progress = taskbar_progress(&build(state, 5_000, project_count, 1), is_seen);

        // Assert
        assert_eq!(progress, expected, "{state:?} of {project_count} projects, seen: {is_seen}");
    }
}
