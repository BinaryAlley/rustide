//! Unit tests for [`ProjectsOfDocuments`].

use std::{path::PathBuf, sync::Arc};

use rustide_workspace::{EntryProject, fixtures::SampleSolutionLoad};

use super::ProjectsOfDocuments;

/// The project that the tests look for.
const LIBRARY: &str = "Sample.Library";

/// Covers DIAG-052 and AGENTS.md rule 24: documents that are edited in turns are each looked up once while the solution has the same tree, and again in
/// another. What was remembered is changed by hand, so that an answer that was looked up again differs from it.
#[test]
fn only_project_of_when_documents_alternate_should_look_each_up_once_for_each_tree() {
    // Arrange
    let sample = SampleSolutionLoad::new();
    let files = ["Shelf.cs", "Basket.cs"];
    let [tree, next_tree] = [(); 2].map(|()| Arc::new(sample.tree_with_files(LIBRARY, &files)));
    let paths = files.map(|name| sample.project_file(LIBRARY, name));
    let mut projects = ProjectsOfDocuments::default();
    let first = paths.each_ref().map(|path| projects.only_project_of(path, &tree).map(|project| project.name));
    for found in projects.found.values_mut() {
        found.project = Some(EntryProject { path: PathBuf::from("Remembered.csproj"), name: "Remembered".to_owned() });
    }

    // Act
    let again = paths.each_ref().map(|path| projects.only_project_of(path, &tree).map(|project| project.name));
    let in_next = paths.each_ref().map(|path| projects.only_project_of(path, &next_tree).map(|project| project.name));

    // Assert
    let both = |name: &str| [(); 2].map(|()| Some(name.to_owned()));
    assert_eq!((first, again, in_next), (both(LIBRARY), both("Remembered"), both(LIBRARY)));
}

/// What was found would pile up otherwise.
#[test]
fn forget_when_a_document_is_closed_should_forget_only_that_one() {
    // Arrange
    let sample = SampleSolutionLoad::new();
    let tree = Arc::new(sample.tree_with_files(LIBRARY, &["Shelf.cs"]));
    let [shelf, elsewhere] = ["Shelf.cs", "Elsewhere.cs"].map(|name| sample.project_file(LIBRARY, name));
    let mut projects = ProjectsOfDocuments::default();
    let found = [&shelf, &elsewhere].map(|path| projects.only_project_of(path, &tree).is_some());

    // Act
    projects.forget(&shelf);

    // Assert
    assert_eq!(found, [true, false]);
    assert_eq!(projects.found.keys().collect::<Vec<_>>(), [&elsewhere]);
}
