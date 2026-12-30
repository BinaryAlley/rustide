//! Unit tests for [`MissingProjects`].

use std::path::PathBuf;

use rustide_host_protocol::{RequestId, TestOutput, TestOutputSeverity, TestsCollectedNotification};

use crate::missing_projects::MissingProjects;

/// Returns what the host says of the test project `name`: how many files the collector left, and the kinds of what it said.
fn collected(name: &str, file_count: usize, severities: &[TestOutputSeverity]) -> TestsCollectedNotification {
    TestsCollectedNotification {
        request_id: RequestId::new(1),
        collector_name: "XPlat Code Coverage".to_owned(),
        project_path: format!("/Shop/{name}.csproj"),
        target_framework: "net10.0".to_owned(),
        file_paths: (0..file_count).map(|number| format!("/files/{number}-coverage.json")).collect(),
        messages: severities.iter().map(|severity| TestOutput { severity: *severity, text: "a text".to_owned() }).collect(),
    }
}

/// Returns the paths of the test projects `names`.
fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|name| PathBuf::from(format!("/Shop/{name}.csproj"))).collect()
}

/// Covers COVERAGE-060: a project whose code is left out as a whole does not look like one that failed.
#[test]
fn new_when_projects_left_no_file_should_tell_those_without_code_from_those_that_failed() {
    // Arrange
    let projects = paths(&["Absent", "Complaining", "Excluded", "Measured"]);
    let left = [
        collected("Complaining", 0, &[TestOutputSeverity::Information, TestOutputSeverity::Error]),
        collected("Excluded", 0, &[TestOutputSeverity::Information]),
        collected("Measured", 1, &[TestOutputSeverity::Warning]),
    ];

    // Act
    let missing = MissingProjects::new(&projects, &left);

    // Assert
    assert_eq!(missing, MissingProjects { without_code: paths(&["Excluded"]), failed: paths(&["Absent", "Complaining"]) });
}

/// Covers COVERAGE-060: with several target frameworks, one that left a file is enough, and one that complained counts as a failure without any.
#[test]
fn new_when_a_project_has_several_frameworks_should_take_them_together() {
    // Arrange
    let projects = paths(&["Both", "Half"]);
    let left = [
        collected("Both", 0, &[TestOutputSeverity::Warning]),
        collected("Both", 0, &[]),
        collected("Half", 0, &[TestOutputSeverity::Error]),
        collected("Half", 1, &[]),
    ];

    // Act
    let missing = MissingProjects::new(&projects, &left);

    // Assert
    assert_eq!(missing, MissingProjects { without_code: Vec::new(), failed: paths(&["Both"]) });
}
