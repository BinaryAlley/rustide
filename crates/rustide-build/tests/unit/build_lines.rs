//! Unit tests for the lines that Rustide adds to the output of a build.

use std::time::Duration;

use rustide_host_protocol::{BuildProject, BuildStartedNotification, ProjectNumber, RequestId};

use crate::{
    build_lines::{build_ended, build_started, lines_left_out, project_started},
    build_state::BuildState,
    ended_build::{EndedBuild, ProjectCounts},
};

#[test]
fn build_started_when_the_time_is_unusual_should_show_what_there_is() {
    // Arrange
    let cases = [
        ("2026-12-18T14:03:27.1234567-05:00", "at 14:03:27"),
        ("2026-12-18T14:03", "at 2026-12-18T14:03"),
        ("2026-12-18Té😀😀", "at 2026-12-18Té😀😀"),
        ("", "at "),
    ];

    for (started_at, expected) in cases {
        let (configuration, platform) = ("Debug".to_owned(), "Any CPU".to_owned());
        let started = BuildStartedNotification { request_id: RequestId::new(1), configuration, platform, project_count: 1, started_at: started_at.to_owned() };

        // Act
        let line = build_started("Shop", &started);

        // Assert
        assert!(line.ends_with(expected), "case: {started_at}: {line}");
    }
}

#[test]
fn project_started_when_the_solution_names_no_configuration_should_leave_it_out() {
    // Arrange
    let cases = [(None, None, " --- Shop.Core: building"), (Some("Debug"), None, " --- Shop.Core: building (Debug)")];

    for (configuration, platform, expected) in cases {
        let path = "/shop/Shop.Core.csproj".to_owned();
        let project = BuildProject { number: ProjectNumber::new(1), path, configuration: configuration.map(str::to_owned), platform };

        // Act
        let line = project_started(&project);

        // Assert
        assert_eq!(line, expected);
    }
}

#[test]
fn lines_left_out_when_it_is_one_should_say_line() {
    // Act
    let lines = [1, 2].map(lines_left_out);

    // Assert
    assert!(lines[0].contains("1 line was"), "unexpected line: {}", lines[0]);
    assert!(lines[1].contains("2 lines were"), "unexpected line: {}", lines[1]);
}

#[test]
fn build_ended_when_the_build_was_cancelled_should_not_say_finished() {
    // Arrange
    let ended = EndedBuild {
        state: BuildState::Cancelled,
        duration: Duration::from_millis(3_140),
        projects: ProjectCounts { succeeded: 1, failed: 0, up_to_date: 0, skipped: 2 },
        error_count: 0,
        warning_count: 0,
    };

    // Act
    let line = build_ended(&ended);

    // Assert
    assert_eq!(line, "=== Build cancelled after 3.1 seconds: 1 succeeded, 0 failed, 0 up to date, 2 skipped ===");
}
