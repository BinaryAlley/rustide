//! Unit tests for [`read_run`].

use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

use rustide_host_protocol::{RequestId, TestsCollectedNotification};

use crate::{
    coverage_scope::CoverageScope,
    run_reading::{is_changed_since, line_count, read_run},
};

mod run_reading_limits;

/// Returns what the host says of the files `paths` of a test project.
fn collected(paths: &[&Path]) -> TestsCollectedNotification {
    TestsCollectedNotification {
        request_id: RequestId::new(1),
        collector_name: "XPlat Code Coverage".to_owned(),
        project_path: "/Shop/Shop.Tests.csproj".to_owned(),
        target_framework: "net10.0".to_owned(),
        file_paths: paths.iter().map(|path| path.to_string_lossy().into_owned()).collect(),
        messages: Vec::new(),
    }
}

/// Covers COVERAGE-015: a damaged file gives nothing and is told of, and the others count all the same.
#[test]
fn read_run_when_a_file_is_damaged_should_read_the_others() {
    // Arrange
    let folder = tempfile::tempdir().expect("there is a temporary folder");
    let [whole, damaged] = ["0-0-coverage.json", "1-0-coverage.json"].map(|name| folder.path().join(name));
    fs::write(&whole, "{}").and_then(|()| fs::write(&damaged, "{\"Shop.dll\"")).expect("the files are written");

    // Act
    let read = read_run(&[collected(&[&whole]), collected(&[&damaged])], folder.path(), &CoverageScope::default(), SystemTime::now());

    // Assert
    assert!(read.results.is_some());
    assert_eq!(read.problems.len(), 1);
}

/// Covers COVERAGE-015: a file outside of the folder that was named for the results is not read.
#[test]
fn read_run_when_a_file_is_in_another_folder_should_not_read_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("there is a temporary folder");
    let elsewhere = folder.path().join("coverage.json");
    fs::write(&elsewhere, "{}").expect("the file is written");

    // Act
    let read = read_run(&[collected(&[&elsewhere])], &folder.path().join("files"), &CoverageScope::default(), SystemTime::now());

    // Assert
    assert!(read.results.is_none());
    assert_eq!(read.problems.len(), 1);
}

/// Covers COVERAGE-053: the lines of a file are counted for each way to end one, and the empty end is none.
#[test]
fn line_count_when_lines_end_in_different_ways_should_count_each_once() {
    // Arrange
    let folder = tempfile::tempdir().expect("there is a temporary folder");
    let path = folder.path().join("Cart.cs");
    let count = |text: &str| fs::write(&path, text).and_then(|()| line_count(&path)).ok();

    // Act
    let counts = ["", "a", "a\n", "a\nb", "a\r\nb\r\n", "a\rb", "\n\n"].map(count);

    // Assert
    assert_eq!(counts, [0, 1, 1, 2, 2, 2, 2].map(Some));
}

/// Covers COVERAGE-041: a file that was written after the build of the run began, or that is gone, is another one.
#[test]
fn is_changed_since_when_the_file_was_written_later_should_say_so() {
    // Arrange
    let folder = tempfile::tempdir().expect("there is a temporary folder");
    let path = folder.path().join("Cart.cs");
    fs::write(&path, "class Cart;").expect("the file is written");
    let written = fs::metadata(&path).and_then(|metadata| metadata.modified()).expect("the file has a time");
    let second = Duration::from_secs(1);

    // Act
    let outcomes = [is_changed_since(&path, written), is_changed_since(&path, written - second), is_changed_since(&folder.path().join("gone"), written)];

    // Assert
    assert_eq!(outcomes, [false, true, true]);
}
