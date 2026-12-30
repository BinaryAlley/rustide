//! Unit tests for the places of the results in a text.

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_workspace::SourcePosition;

use crate::listed_declaration::{offset_of_place, place_of_offset};

/// Returns the place at `line` and `column`.
const fn at(line: u32, column: u32) -> SourcePosition {
    SourcePosition { line, column: Some(column) }
}

/// Covers REFHINT-060: columns count UTF-16 code units, and a place leads back to where it came from.
#[test]
fn place_of_offset_when_letters_have_several_units_should_count_the_units() {
    // Arrange
    let text = "a\n\u{e9}\u{1f600}x\n";
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    for (letter, expected) in [('a', at(1, 1)), ('\u{e9}', at(2, 1)), ('\u{1f600}', at(2, 2)), ('x', at(2, 4))] {
        let offset = ByteOffset::new(text.find(letter).unwrap_or_default());

        // Act
        let place = place_of_offset(&snapshot, offset);

        // Assert
        assert_eq!(place, Some(expected), "{letter}");
        assert_eq!(offset_of_place(&snapshot, expected), Some(offset), "{letter}");
    }
}

/// Covers REFHINT-060: a column behind the line leads to its end, and a line that is not there nowhere.
#[test]
fn offset_of_place_when_the_place_is_not_in_the_text_should_stay_in_its_line() {
    let snapshot = TextSnapshot::new("ab\ncd", TextVersion::default());
    assert_eq!(offset_of_place(&snapshot, at(1, 99)), Some(ByteOffset::new(2)));
    assert_eq!(offset_of_place(&snapshot, at(2, u32::MAX)), Some(ByteOffset::new(5)));
    for place in [at(0, 1), at(3, 1), at(1, 0)] {
        assert_eq!(offset_of_place(&snapshot, place), None, "{place:?}");
    }
}
