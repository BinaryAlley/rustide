//! Unit tests for [`RegionName`].

use crate::RegionName;

/// Covers EDITOR-152: the white space around a name does not count, and its letter case and number do.
#[test]
fn new_when_names_differ_should_tell_them_apart_by_what_counts() {
    // Arrange
    let name = RegionName::new("Fields", 1);

    // Act
    let is_same = [(" Fields\t", 1), ("fields", 1), ("Fields", 2)].map(|(other, number)| RegionName::new(other, number) == name);

    // Assert
    assert_eq!(is_same, [true, false, false]);
}

/// Covers EDITOR-152: of a long name the beginning counts, cut between two characters.
#[test]
fn new_when_the_name_is_very_long_should_keep_its_beginning() {
    // Arrange
    let long = "ä".repeat(5_000);

    // Act
    let name = RegionName::new(&long, 1);

    // Assert
    assert!(long.starts_with(name.name()) && name.name().chars().count() == 200, "{}", name.name());
}
