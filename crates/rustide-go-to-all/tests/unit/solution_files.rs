//! Unit tests for [`SolutionFiles`].

use std::path::Path;

use rustide_workspace::fixtures::SampleSolutionLoad;

use super::SolutionFiles;

/// Covers GOTOALL-009 and GOTOALL-011: every file of the solution is there once, with its project and its place, in the order of the places.
#[test]
fn of_when_a_solution_is_loaded_should_list_its_files_with_their_projects() {
    // Arrange
    let load = SampleSolutionLoad::new();

    // Act
    let files = SolutionFiles::of(&load.tree());

    // Assert
    let customer = files.get(&load.project_file("Sample.Library", "customer.json")).expect("the file is in a project");
    let project = customer.project.as_ref().expect("the file has a project");
    assert_eq!((customer.name.as_str(), project.name.as_str()), ("customer.json", "Sample.Library"));
    assert!(Path::new(&customer.place).starts_with("Sample.Library"), "{}", customer.place);
    assert!(files.get(&load.project_path("Sample.Library")).is_some(), "the project file is one of them");
    assert!(files.files.iter().any(|file| file.name == "readme.md" && file.project.is_none()), "a solution item has no project");
    let places: Vec<String> = files.files.iter().map(|file| file.place.to_lowercase()).collect();
    assert!(places.is_sorted(), "{places:?}");
    let mut paths: Vec<_> = files.files.iter().map(|file| &file.path).collect();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), files.files.len());
}

/// Covers GOTOALL-007: the current document is looked at also when it is in no project.
#[test]
fn only_when_the_file_is_not_of_the_solution_should_hold_it_all_the_same() {
    // Arrange
    let load = SampleSolutionLoad::new();
    let files = SolutionFiles::of(&load.tree());
    let known = load.project_file("Sample.Library", "customer.json");

    for (path, has_project) in [(known.as_path(), true), (Path::new("elsewhere/note.txt"), false)] {
        // Act
        let only = files.only(path);

        // Assert
        assert_eq!(only.files.len(), 1, "{path:?}");
        assert_eq!(only.get(path).map(|file| file.project.is_some()), Some(has_project), "{path:?}");
    }
}
