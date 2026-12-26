//! Unit tests for [`NameChanges`].

use crate::NameChanges;

/// Returns `names` as a list of owned names.
fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Covers BUILDCONFIG-055: a new name takes the place of one that is gone from the same place, every other one comes after the name before it, and what stays
/// is no change.
#[test]
fn between_when_names_differ_should_tell_replaced_added_and_gone_ones() {
    let cases = [
        (&["Debug", "Release"][..], &["Debug", "Release"][..], NameChanges::default()),
        (&["Debug", "Release"], &["Dev", "Release"], NameChanges { replaced: vec![(0, "Dev".to_owned())], ..NameChanges::default() }),
        (&["Debug", "Release"], &["DEBUG", "Release"], NameChanges { replaced: vec![(0, "DEBUG".to_owned())], ..NameChanges::default() }),
        (&["Debug", "Release"], &["Debug", "Staging", "Release"], NameChanges { added: vec![(Some(0), "Staging".to_owned())], ..NameChanges::default() }),
        (&["Debug", "Release"], &["First", "Debug", "Release"], NameChanges { added: vec![(None, "First".to_owned())], ..NameChanges::default() }),
        (&["Debug", "Release"], &["Release"], NameChanges { gone: vec![0], ..NameChanges::default() }),
        (&["Debug"], &["Dev", "Test"], NameChanges { replaced: vec![(0, "Dev".to_owned())], added: vec![(Some(0), "Test".to_owned())], gone: Vec::new() }),
    ];
    for (old, new, expected) in cases {
        // Act
        let changes = NameChanges::between(&owned(old), &owned(new));

        // Assert
        assert_eq!(changes, expected, "case: {old:?} to {new:?}");
        assert_eq!(changes.is_empty(), expected == NameChanges::default(), "case: {old:?} to {new:?}");
    }
}

/// Covers BUILDCONFIG-055: a name is looked up whatever its letter case, and a name that is not in the list stays.
#[test]
fn name_after_when_asked_should_return_the_new_name_or_none_for_a_gone_one() {
    // Arrange
    let old = owned(&["Debug", "Release", "Old"]);
    let changes = NameChanges::between(&old, &owned(&["Dev", "Release"]));

    // Act
    let names = ["DEBUG", "release", "Old", "Other"].map(|name| changes.name_after(&old, name));

    // Assert
    assert_eq!(names, [Some("Dev"), Some("release"), None, Some("Other")]);
}
