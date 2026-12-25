//! Unit tests for the arithmetic of formatting code: where edits go when the text has changed, and how many lines they change.

use rustide_editor::{EditorSettings, Selection};
use rustide_text::{LineEnding, TextBuffer};

use super::*;

/// Three lines, each of which begins at a multiple of four.
const LINES: &str = "aaa\nbbb\nccc";

/// Returns the edit that replaces the bytes from `start` to `end` by `text`.
fn edit(start: usize, end: usize, text: &str) -> TextEdit {
    TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), text)
}

/// Covers FORMAT-014 and FORMAT-023.
#[test]
fn moved_edits_when_other_lines_changed_should_move_the_edits_with_their_lines() {
    // Arrange
    let asked = TextBuffer::new(LINES).snapshot();
    let edits = [edit(5, 6, ""), edit(6, 6, "xx")];
    let cases = [
        ("nothing", vec![], 0_isize),
        ("behind", vec![edit(8, 8, "x")], 0),
        ("text before", vec![edit(1, 1, "xyz")], 3),
        ("less before", vec![edit(0, 2, "")], -2),
        ("at the end of the line before", vec![edit(3, 3, "x")], 1),
        ("before and behind", vec![edit(0, 1, "wxyz"), edit(9, 10, "")], 3),
    ];

    for (case, changes, distance) in cases {
        // Act
        let moved = moved_edits(&edits, &changes, &asked);

        // Assert
        let place = |offset: usize| offset.saturating_add_signed(distance);
        assert_eq!(moved, Some(vec![edit(place(5), place(6), ""), edit(place(6), place(6), "xx")]), "{case}");
    }
}

/// Covers FORMAT-014 and FORMAT-023.
#[test]
fn moved_edits_when_a_line_of_them_changed_should_return_none() {
    // Arrange
    let asked = TextBuffer::new(LINES).snapshot();
    let edits = [edit(5, 6, "")];
    let cases = [
        ("at the beginning", edit(4, 4, "x")),
        ("at the end", edit(7, 7, "x")),
        ("inside", edit(5, 5, "x")),
        ("the line break before", edit(3, 4, "")),
        ("the line break behind", edit(7, 8, "")),
        ("everything", edit(0, 11, "x")),
    ];

    for (case, change) in cases {
        // Act
        let moved = moved_edits(&edits, &[change], &asked);

        // Assert
        assert_eq!(moved, None, "{case}");
    }
}

/// Covers FORMAT-023.
#[test]
fn moved_edits_when_only_the_last_of_them_is_in_a_changed_line_should_return_none() {
    // Arrange
    let asked = TextBuffer::new(LINES).snapshot();

    // Act
    let moved = moved_edits(&[edit(0, 1, ""), edit(9, 9, " ")], &[edit(5, 5, "x"), edit(10, 10, "x")], &asked);

    // Assert
    assert_eq!(moved, None);
}

/// Covers FORMAT-017.
#[test]
fn changed_line_count_when_edits_change_lines_should_count_each_new_line_once() {
    // Arrange
    let cases = [
        ("none", "a b", vec![], 0),
        ("two in a line", "a b c", vec![edit(1, 2, ""), edit(3, 4, "")], 1),
        ("two lines", "a \nb ", vec![edit(1, 2, ""), edit(4, 5, "")], 2),
        ("a brace on a line of its own", "if {", vec![edit(2, 3, "\n")], 2),
        ("with a carriage return", "if {", vec![edit(2, 3, "\r\n")], 2),
        ("with a carriage return alone", "if {", vec![edit(2, 3, "\r")], 2),
        ("a line that is joined", "a\nb", vec![edit(1, 2, " ")], 1),
        ("an indentation with the line break before it", "a\n  b", vec![edit(1, 4, "\n b")], 1),
        ("the same text", "a b", vec![edit(1, 2, " ")], 0),
    ];

    for (case, text, edits, expected) in cases {
        // Act
        let count = changed_line_count(&edits, &TextBuffer::new(text).snapshot());

        // Assert
        assert_eq!(count, expected, "{case}");
    }
}

/// Covers FORMAT-010.
#[test]
fn place_of_new_text_when_edits_add_text_should_be_all_of_it() {
    // Arrange
    let cases = [
        ("no edit", vec![], None),
        ("an insertion", vec![edit(2, 2, "abc")], Some((2, 5))),
        ("over a selection", vec![edit(2, 6, "abc")], Some((2, 5))),
        ("a deletion", vec![edit(2, 6, "")], None),
        ("two places", vec![edit(2, 3, ""), edit(5, 5, "abc")], Some((2, 7))),
    ];

    for (case, edits, expected) in cases {
        // Act
        let place = place_of_new_text(&edits);

        // Assert
        assert_eq!(place, expected.map(|(start, end)| ByteOffset::new(start)..ByteOffset::new(end)), "{case}");
    }
}

/// Covers FORMAT-004: the line of the caret does not include its line break, whichever that is, and an empty line is an empty range.
#[test]
fn scope_when_nothing_is_selected_should_be_the_line_without_its_break() {
    // Arrange
    let cases = [("first", "ab\r\ncd", 1, 0..2), ("last", "ab\r\ncd", 5, 4..6), ("empty", "ab\n\ncd", 3, 3..3), ("no text", "", 0, 0..0)];

    for (case, text, caret, expected) in cases {
        let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        model.set_selection(Selection::new(ByteOffset::new(caret), ByteOffset::new(caret)));

        // Act
        let scope = FormattingCommand::Selection.scope(&model);

        // Assert
        assert_eq!(scope, FormattingScope::Range(ByteOffset::new(expected.start)..ByteOffset::new(expected.end)), "{case}");
    }
}
