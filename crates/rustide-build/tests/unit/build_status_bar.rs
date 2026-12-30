//! Unit tests for the texts that the status bar shows of a build (BUILD-053).

use std::{path::Path, time::Duration};

use rustide_host_protocol::BuildTask;

use crate::{
    build_state::BuildState,
    build_status_bar::{CROSS_ICON, status_items, status_text},
    ended_build::ProjectCounts,
    shown_build::ShownBuild,
};

/// Returns a build in `state` of 12 projects that has run for `seconds`, of which `projects` have ended and Shop.Web started last.
fn build(state: BuildState, seconds: u64, projects: ProjectCounts) -> ShownBuild {
    let last_started_project = Some("Shop.Web".to_owned());
    ShownBuild {
        task: BuildTask::Build,
        state,
        duration: Duration::from_secs(seconds),
        project_count: 12,
        projects,
        last_started_project,
        error_count: 0,
        warning_count: 0,
    }
}

#[test]
fn status_text_when_a_build_runs_should_show_its_time_and_never_more_projects_than_there_are() {
    // Arrange
    let cases = [
        (0, 0, "Building 1 of 12 (0:00): Shop.Web"),
        (41, 2, "Building 3 of 12 (0:41): Shop.Web"),
        (599, 8, "Building 9 of 12 (9:59): Shop.Web"),
        (600, 9, "Building 10 of 12 (10:00): Shop.Web"),
        (3_599, 11, "Building 12 of 12 (59:59): Shop.Web"),
        (3_600, 12, "Building 12 of 12 (1:00:00): Shop.Web"),
        (3_761, u32::MAX, "Building 12 of 12 (1:02:41): Shop.Web"),
    ];

    for (seconds, succeeded, expected) in cases {
        // Act
        let text = status_text(&build(BuildState::Running, seconds, ProjectCounts { succeeded, ..ProjectCounts::default() }));

        // Assert
        assert_eq!(text.as_deref(), Some(expected));
    }
}

#[test]
fn status_text_when_no_project_has_started_should_say_that_the_build_started() {
    // Arrange
    let skipped = ProjectCounts { skipped: 2, ..ProjectCounts::default() };
    let waiting = ShownBuild { last_started_project: None, ..build(BuildState::Running, 41, skipped) };

    // Act
    let text = status_text(&waiting);

    // Assert
    assert_eq!(text.as_deref(), Some("Build started..."));
}

#[test]
fn status_text_when_a_build_has_ended_should_say_what_matters_most() {
    // Arrange
    let counts = |succeeded: u32, up_to_date: u32, skipped: u32| ProjectCounts { succeeded, failed: 0, up_to_date, skipped };
    let cases = [
        (BuildState::Succeeded, counts(0, 2, 1), [0, 0], Some("Build succeeded, everything is up to date")),
        (BuildState::Succeeded, counts(0, 2, 0), [0, 1], Some("Build succeeded, 1 warning")),
        (BuildState::Succeeded, counts(0, 0, 3), [0, 0], Some("Build succeeded, there was nothing to build")),
        (BuildState::Succeeded, counts(1, 2, 3), [0, 0], Some("Build succeeded")),
        (BuildState::Failed, counts(1, 0, 0), [0, 7], Some("Build failed")),
        (BuildState::Failed, counts(1, 0, 0), [1, 0], Some("Build failed, 1 error")),
        (BuildState::Cancelled, counts(1, 0, 2), [3, 4], Some("Build cancelled")),
        (BuildState::NotStarted, counts(0, 0, 0), [0, 0], None),
    ];

    for (state, projects, [error_count, warning_count], expected) in cases {
        // Act
        let text = status_text(&ShownBuild { error_count, warning_count, ..build(state, 5, projects) });

        // Assert
        assert_eq!(text.as_deref(), expected, "{state:?}");
    }
}

/// Covers AGENTS.md rule 16 for the icon that no command has: it is drawn by us.
#[test]
fn status_items_when_a_build_runs_should_use_an_icon_that_was_drawn() {
    // Arrange
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source").join(format!("{CROSS_ICON}.pcraft"));

    // Act
    let item_counts =
        [BuildState::Running, BuildState::Cancelling, BuildState::Failed].map(|state| status_items(&build(state, 1, ProjectCounts::default())).len());

    // Assert
    assert_eq!(item_counts, [2, 2, 0]);
    assert!(source.is_file(), "{CROSS_ICON} was not drawn");
}

/// Covers BUILD-053: every text names the work that is done.
#[test]
fn status_text_when_the_work_is_another_should_name_it() {
    // Arrange
    let nothing = ProjectCounts::default();
    let cases = [
        (BuildTask::Rebuild, BuildState::Running, "Rebuilding 1 of 12 (0:05): Shop.Web"),
        (BuildTask::Rebuild, BuildState::Failed, "Rebuild failed"),
        (BuildTask::Clean, BuildState::Cancelling, "Cancelling clean..."),
        (BuildTask::Clean, BuildState::Succeeded, "Clean succeeded, there was nothing to clean"),
        (BuildTask::Pack, BuildState::Running, "Packing 1 of 12 (0:05): Shop.Web"),
        (BuildTask::Pack, BuildState::Cancelled, "Pack cancelled"),
    ];

    for (task, state, expected) in cases {
        // Act
        let text = status_text(&ShownBuild { task, ..build(state, 5, nothing) });

        // Assert
        assert_eq!(text.as_deref(), Some(expected), "{task:?} {state:?}");
    }
}
