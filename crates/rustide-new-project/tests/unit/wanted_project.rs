//! Unit tests for [`WantedProject`]. Its reading and writing are tested through the command.

use std::path::Path;

use crate::wanted_project::{WantedProject, folder_names};

/// Covers NEWPROJ-068: a path counts from the folder of the solution, spaces around it do not count, and parent folders in it are worked out.
#[test]
fn new_when_the_path_is_relative_should_count_from_the_folder_of_the_solution() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution = folder.path().join("Shop.slnx");
    let absolute = folder.path().join("Library").join("My Library.csproj");

    for path in ["Library/My Library.csproj", " App/../Library/My Library.csproj ", absolute.to_str().expect("the path is text")] {
        // Act
        let wanted = WantedProject::new(path, Some("Tools"), &solution);

        // Assert
        let wanted = wanted.expect("a path is given");
        assert_eq!((&wanted.path, wanted.name().as_str()), (&absolute, "My Library"), "case: {path}");
        assert_eq!((wanted.solution_folder.as_slice(), &wanted.solution), (["Tools".to_owned()].as_slice(), &solution));
    }
    assert_eq!(WantedProject::new(" ", None, Path::new("Shop.slnx")), Err("The path of the project file is missing.".to_owned()));
}

/// Covers NEWPROJ-068: the names of the folders have slashes between them, and nothing between two slashes is no folder.
#[test]
fn folder_names_when_given_a_path_of_names_should_return_them_from_the_top() {
    // Arrange
    let cases: [(Option<&str>, &[&str]); 5] =
        [(None, &[]), (Some(""), &[]), (Some("Tools"), &["Tools"]), (Some("/Tools/Inner parts/"), &["Tools", "Inner parts"]), (Some("a// b "), &["a", "b"])];

    for (given, expected) in cases {
        // Act
        let names = folder_names(given);

        // Assert
        assert_eq!(names, expected, "case: {given:?}");
    }
}
