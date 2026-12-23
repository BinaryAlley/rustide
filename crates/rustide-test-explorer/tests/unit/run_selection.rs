//! Unit tests for [`RunSelection`].

use std::path::PathBuf;

use rustide_host_protocol::TestProjectSelection;

use crate::run_selection::{ChosenTests, RunSelection, TestName};

/// Returns the name of the test `identifier` of the project `project` built for `framework`.
fn name_of(project: &str, framework: &str, identifier: &str) -> TestName {
    (PathBuf::from(project), framework.to_owned(), identifier.to_owned())
}

/// Covers TESTEXP-122: a run of all tests names no project, so that the host runs what it finds.
#[test]
fn to_projects_when_all_tests_are_selected_should_name_no_project() {
    // Arrange
    let selection = RunSelection::All;

    // Act
    let projects = selection.to_projects();

    // Assert
    assert_eq!(projects, None);
    assert!(!selection.is_empty());
}

/// Covers TESTEXP-122: chosen tests are named by project and framework, each pair once with its identifiers in the order in which they were chosen.
#[test]
fn to_projects_when_tests_are_selected_should_name_them_by_project_and_framework() {
    // Arrange
    let selection = RunSelection::Tests(vec![
        name_of("/shop/Shop.Tests/Shop.Tests.csproj", "net11.0", "b"),
        name_of("/shop/Cart.Tests/Cart.Tests.csproj", "net11.0", "c"),
        name_of("/shop/Shop.Tests/Shop.Tests.csproj", "net10.0", "b"),
        name_of("/shop/Shop.Tests/Shop.Tests.csproj", "net11.0", "a"),
    ]);
    let project = |path: &str, framework: &str, identifiers: &[&str]| TestProjectSelection {
        project_path: PathBuf::from(path).to_string_lossy().into_owned(),
        target_framework: Some(framework.to_owned()),
        test_identifiers: Some(identifiers.iter().map(|identifier| (*identifier).to_owned()).collect()),
    };

    // Act
    let projects = selection.to_projects();

    // Assert
    let expected = vec![
        project("/shop/Cart.Tests/Cart.Tests.csproj", "net11.0", &["c"]),
        project("/shop/Shop.Tests/Shop.Tests.csproj", "net10.0", &["b"]),
        project("/shop/Shop.Tests/Shop.Tests.csproj", "net11.0", &["b", "a"]),
    ];
    assert_eq!(projects, Some(expected));
    assert!(!selection.is_empty());
}

/// Covers TESTEXP-030: a selection of no test is empty, so that nothing is built or started for it.
#[test]
fn is_empty_when_no_test_is_selected_should_say_so() {
    // Arrange
    let selection = RunSelection::Tests(Vec::new());

    // Act
    let is_empty = selection.is_empty();

    // Assert
    assert!(is_empty);
    assert_eq!(selection.to_projects(), Some(Vec::new()));
}

/// Covers TESTEXP-122: the chosen tests are handed over with the names that a request gives them, or without any when all tests run.
#[test]
fn new_when_tests_are_chosen_should_name_them_as_the_request_does() {
    // Arrange
    let some = RunSelection::Tests(vec![name_of("/shop/Shop.Tests/Shop.Tests.csproj", "net11.0", "b")]);

    // Act
    let (of_some, of_all) = (ChosenTests::new(some.clone()), ChosenTests::new(RunSelection::All));

    // Assert
    assert_eq!((of_some.selection.as_ref(), of_some.projects), (&some, some.to_projects()));
    assert_eq!((of_all.selection.as_ref(), of_all.projects), (&RunSelection::All, None));
}
