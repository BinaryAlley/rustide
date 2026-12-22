//! Unit tests for the startup items (STARTBAR-011, STARTBAR-014).

use std::path::{Path, PathBuf};

use crate::startup_candidate::{StartupCandidate, startup_items, startup_project};

/// Returns the project `name` in a folder of its own under `/solutions`, shown as `label`, which can be started or not.
fn candidate(name: &str, label: &str, can_be_started: bool) -> StartupCandidate {
    let path = PathBuf::from("/solutions").join(label).join(format!("{name}.csproj"));
    StartupCandidate { path, name: name.to_owned(), label: label.to_owned(), can_be_started }
}

/// Covers STARTBAR-011: the list has the projects that can be started, in alphabetical order whatever the case of their names, and no libraries.
#[test]
fn startup_items_when_projects_are_of_each_kind_should_list_those_that_can_be_started_in_alphabetical_order() {
    // Arrange
    let candidates =
        [candidate("zeta", "zeta", true), candidate("Library", "Library", false), candidate("Beta", "Beta", true), candidate("alpha", "alpha", true)];

    // Act
    let items = startup_items(&candidates);

    // Assert
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["alpha", "Beta", "zeta"]);
    assert!(items.iter().all(|item| item.can_be_started));
}

/// Covers STARTBAR-011: projects of one name stand together, in the order of what tells them apart.
#[test]
fn startup_items_when_two_projects_share_a_name_should_order_them_by_their_labels() {
    // Arrange
    let candidates = [candidate("App", "App (Two)", true), candidate("Api", "Api", true), candidate("App", "App (One)", true)];

    // Act
    let items = startup_items(&candidates);

    // Assert
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["Api", "App (One)", "App (Two)"]);
}

#[test]
fn startup_items_when_nothing_can_be_started_should_be_empty() {
    // Arrange
    let candidates = [candidate("Library", "Library", false)];

    // Act
    let items = startup_items(&candidates);

    // Assert
    assert_eq!(items, Vec::<&StartupCandidate>::new());
}

/// Covers STARTBAR-014: without a chosen project, the item at first is the first project of the solution file that can be started.
#[test]
fn startup_project_when_none_is_chosen_should_be_the_first_that_can_be_started() {
    // Arrange
    let candidates = [candidate("Library", "Library", false), candidate("Zeta", "Zeta", true), candidate("Alpha", "Alpha", true)];

    // Act
    let project = startup_project(None, &candidates);

    // Assert
    assert_eq!(project.map(|found| found.name.as_str()), Some("Zeta"));
}

/// Covers STARTBAR-014: the chosen project counts, also one that cannot be started, as Set as Startup Project can choose.
#[test]
fn startup_project_when_one_of_the_solution_is_chosen_should_be_that_one() {
    // Arrange
    let candidates = [candidate("Library", "Library", false), candidate("Zeta", "Zeta", true), candidate("Alpha", "Alpha", true)];

    for chosen in ["Alpha", "Library"] {
        let path = candidates.iter().find(|known| known.name == chosen).map(|known| known.path.clone());

        // Act
        let project = startup_project(path.as_deref(), &candidates);

        // Assert
        assert_eq!(project.map(|found| found.name.as_str()), Some(chosen));
    }
}

/// Covers the edge case "The remembered startup project is no longer in the solution".
#[test]
fn startup_project_when_the_chosen_one_is_not_in_the_solution_should_be_the_first_that_can_be_started() {
    // Arrange
    let candidates = [candidate("Library", "Library", false), candidate("Zeta", "Zeta", true)];

    // Act
    let project = startup_project(Some(Path::new("/solutions/Gone/Gone.csproj")), &candidates);

    // Assert
    assert_eq!(project.map(|found| found.name.as_str()), Some("Zeta"));
}

/// Covers the edge case "No project that can be started".
#[test]
fn startup_project_when_nothing_can_be_started_should_be_none() {
    // Arrange
    let candidates = [candidate("Library", "Library", false)];

    // Act
    let project = startup_project(None, &candidates);

    // Assert
    assert!(project.is_none());
}
