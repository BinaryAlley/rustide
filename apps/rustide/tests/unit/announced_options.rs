//! Unit tests for the list of planned entries of the options window: what would get lost without an error.

use std::collections::BTreeSet;

use super::*;

/// Covers OPTIONS-076, its last sentence: [`register_options_entry`] ignores an id that is there already, so an entry with the id of another one would be
/// missing in the tree and nobody would be told.
#[test]
fn entries_when_listed_should_have_an_id_of_their_own_each() {
    // Arrange
    let mut seen = BTreeSet::new();

    // Act
    let repeated: Vec<&(&str, &str)> = ENTRIES.iter().filter(|(id, _)| !seen.insert(*id)).collect();

    // Assert
    assert_eq!(repeated, Vec::<&(&str, &str)>::new());
}

/// Covers OPTIONS-071 for Rustide's own entries: one whose parent nobody announces would never be shown.
#[test]
fn entries_when_listed_should_come_after_what_they_are_in() {
    // Arrange
    let mut seen = BTreeSet::new();

    // Act
    let lost: Vec<&str> = ENTRIES
        .iter()
        .filter_map(|(id, _)| {
            let is_lost = id.rsplit_once('.').is_some_and(|(parent, _)| !seen.contains(parent));
            seen.insert(*id);
            is_lost.then_some(*id)
        })
        .collect();

    // Assert
    assert_eq!(lost, Vec::<&str>::new());
}
