//! Unit tests for [`text_at_hand`] and [`place_at_hand`].

use rustide_text::{ByteOffset, LineIndex, TextPosition, TextSnapshot, TextVersion};

use crate::{place_at_hand, text_at_hand};

/// The longest text that the tests take.
const MAXIMUM_LENGTH: usize = 10_000;

/// Returns the text that `selected`, the line and the column of both ends, leads to in `text`.
fn at_hand(text: &str, [start, end]: [(usize, usize); 2]) -> Option<String> {
    let position = |(line, column)| TextPosition::new(LineIndex::new(line), ByteOffset::new(column));
    text_at_hand(&TextSnapshot::new(text, TextVersion::default()), (position(start), position(end)), MAXIMUM_LENGTH)
}

/// Covers FINDFILES-005: what is selected, or else the word at the caret, or else nothing, so that the last text stays.
#[test]
fn text_at_hand_when_asked_for_should_return_the_selected_text_or_the_word_at_the_caret() {
    let text = "var größe_2 = a + b;\nnext";
    let cases = [
        ("a selection", [(0, 12), (0, 19)], Some("2 = a +")),
        ("a selection over two lines", [(0, 0), (1, 2)], None),
        ("inside a word", [(0, 6), (0, 6)], Some("größe_2")),
        ("before a word", [(0, 4), (0, 4)], Some("größe_2")),
        ("behind a word", [(0, 3), (0, 3)], Some("var")),
        ("behind the last word", [(1, 4), (1, 4)], Some("next")),
        ("between two spaces and a sign", [(0, 18), (0, 18)], None),
        ("behind the semicolon", [(0, 22), (0, 22)], None),
    ];
    for (case, selected, expected) in cases {
        // Act
        let found = at_hand(text, selected);

        // Assert
        assert_eq!(found.as_deref(), expected, "{case}");
    }
}

/// Covers FINDFILES-005: a text that no search takes is left out, however the user reaches it.
#[test]
fn text_at_hand_when_the_text_is_too_long_to_search_for_should_return_nothing() {
    for (length, expected) in [(MAXIMUM_LENGTH, Some(MAXIMUM_LENGTH)), (MAXIMUM_LENGTH + 1, None)] {
        // Arrange
        let text = "x".repeat(length);

        // Act
        let selected = at_hand(&text, [(0, 0), (0, length)]);
        let at_caret = at_hand(&text, [(0, length), (0, length)]);

        // Assert
        assert_eq!(selected.map(|found| found.len()), expected, "{length}");
        assert!(at_caret.is_none_or(|found| found.len() <= MAXIMUM_LENGTH), "{length}");
    }
}

/// Covers QUICKFIND-010 and QUICKFIND-012: the place is that of the word or the selection, wherever in the word the caret is.
#[test]
fn place_at_hand_when_asked_for_should_return_where_the_text_is() {
    let text = "one\nvar cart_2 = a;\n";
    let cases =
        [("a selection", (6, 9), Some(6..9)), ("inside a word", (10, 10), Some(8..14)), ("behind a word", (14, 14), Some(8..14)), ("no word", (16, 16), None)];
    for (case, (start, end), expected) in cases {
        // Arrange
        let snapshot = TextSnapshot::new(text, TextVersion::default());
        let selected = (snapshot.position_of(ByteOffset::new(start)), snapshot.position_of(ByteOffset::new(end)));

        // Act
        let place = place_at_hand(&snapshot, selected, MAXIMUM_LENGTH);

        // Assert
        assert_eq!(place.map(|found| found.start.get()..found.end.get()), expected, "{case}");
    }
}
