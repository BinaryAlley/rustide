//! Unit tests for where a place is after the edits of a rename.

use rustide_language::{ChangedPlace, Utf16Place};

use super::place_after;

/// Returns an edit that puts `text` in the place of the code units from `start` to `end`.
fn edit(start: u32, end: u32, text: &str) -> ChangedPlace {
    ChangedPlace { range: Utf16Place::new(start)..Utf16Place::new(end), text: text.to_owned() }
}

/// Covers RENAME-019: the place behind the old name becomes that behind what is written for it, whatever part of the name an edit replaces.
#[test]
fn place_after_when_edits_are_before_or_around_should_be_behind_the_new_text() {
    let cases = [
        (vec![], 10),
        (vec![edit(6, 10, "Hamper")], 12),
        (vec![edit(0, 2, ""), edit(6, 10, "Hamper")], 10),
        (vec![edit(6, 7, "D")], 10),
        (vec![edit(6, 12, "Hamper()")], 14),
        (vec![edit(6, 10, "\u{1f600}")], 8),
        (vec![edit(11, 15, "Hamper")], 10),
    ];
    for (edits, expected) in cases {
        // Arrange
        let place = 10;

        // Act
        let moved = place_after(&edits, place);

        // Assert
        assert_eq!(moved, expected, "{edits:?}");
    }
}
