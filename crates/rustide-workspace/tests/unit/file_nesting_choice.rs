//! Unit tests for [`FileNestingChoice`] and [`FileNestingSet`].

use std::path::Path;

use crate::{FileNestingChoice, FileNestingSet};

/// Covers SENEST-010.
#[test]
fn default_when_called_should_be_on_with_the_set_default() {
    // Act
    let choice = FileNestingChoice::default();

    // Assert
    assert_eq!(choice, FileNestingChoice { is_on: true, set: FileNestingSet::Default });
}

/// Covers SENEST-003, SENEST-005 and SENEST-009: only off leaves no rules at all, so that not even what a project says counts.
#[test]
fn rules_for_when_the_set_and_the_kind_of_project_differ_should_return_the_rules_for_both() {
    // Arrange
    let (library, container) = (Path::new("/s/Library.csproj"), Path::new("/s/Compose.DCPROJ"));
    let cases = [
        (true, FileNestingSet::Default, library, true, "Some(WebFiles)"),
        (true, FileNestingSet::Default, library, false, "Some(Nothing)"),
        (true, FileNestingSet::Default, container, false, "Some(YamlFiles)"),
        (true, FileNestingSet::Web, library, false, "Some(WebFiles)"),
        (true, FileNestingSet::Web, container, false, "Some(WebFiles)"),
        (false, FileNestingSet::Default, library, true, "None"),
        (false, FileNestingSet::Web, container, false, "None"),
    ];

    for (is_on, set, path, is_web_project, expected) in cases {
        // Act
        let rules = FileNestingChoice { is_on, set }.rules_for(path, is_web_project);

        // Assert
        assert_eq!(format!("{rules:?}"), expected, "on: {is_on}, set: {set:?}, path: {path:?}, web: {is_web_project}");
    }
}

/// Covers SENEST-005 and SENEST-006: the sets are Default and Web, and commands find each by its name only.
#[test]
fn from_name_when_the_name_is_that_of_a_set_should_return_it_and_otherwise_nothing() {
    // Act
    let found = FileNestingSet::ALL.map(|set| FileNestingSet::from_name(set.name()));
    let others = ["", "Web", "off", "everything"].map(FileNestingSet::from_name);

    // Assert
    assert_eq!(found, FileNestingSet::ALL.map(Some));
    assert_eq!(others, [None; 4]);
    assert_eq!(FileNestingSet::ALL.map(FileNestingSet::label), ["Default", "Web"]);
}
