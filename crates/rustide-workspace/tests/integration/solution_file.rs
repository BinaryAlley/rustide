//! Integration tests for [`SolutionFile`].

use std::fs;

use rustide_workspace::{SolutionFile, WorkspaceError};

#[test]
fn read_when_file_exists_should_read_its_projects() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("SampleSolution.slnx");
    fs::write(&path, "<Solution><Project Path=\"Sample.App/Sample.App.csproj\" /></Solution>").expect("the solution file can be written");

    // Act
    let result = SolutionFile::read(&path);

    // Assert
    let solution = result.expect("the solution file is valid");
    assert_eq!(solution.project_paths(), vec![folder.path().join("Sample.App").join("Sample.App.csproj")]);
}

#[test]
fn read_when_file_is_missing_should_return_solution_file_unreadable() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let result = SolutionFile::read(&folder.path().join("Missing.slnx"));

    // Assert
    assert!(matches!(result, Err(WorkspaceError::SolutionFileUnreadable { .. })), "unexpected result: {result:?}");
}
