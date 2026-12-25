//! Unit tests for [`UnnecessaryCodeMap`](super::UnnecessaryCodeMap), through the editor model that owns it.

use std::ops::Range;

use rustide_language::{UnnecessaryCode, UnnecessaryCodeKind};
use rustide_text::{ByteOffset, LineEnding, TextEdit};

use crate::{EditorModel, EditorSettings};

/// A text whose words are the pieces of these tests.
const TEXT: &str = "one two three four";

/// Returns an editor with [`TEXT`].
fn model() -> EditorModel {
    EditorModel::new(TEXT, LineEnding::LineFeed, EditorSettings::default())
}

/// Returns the bytes `range`.
fn bytes(range: Range<usize>) -> Range<ByteOffset> {
    ByteOffset::new(range.start)..ByteOffset::new(range.end)
}

/// Returns pieces at `ranges`, all of one kind.
fn pieces(ranges: &[(usize, usize)]) -> Vec<UnnecessaryCode> {
    ranges.iter().map(|&(start, end)| UnnecessaryCode { range: bytes(start..end), kind: UnnecessaryCodeKind::RedundantCast }).collect()
}

/// Returns where the pieces of `model` are.
fn places(model: &EditorModel) -> Vec<(usize, usize)> {
    model.unnecessary_code().iter().map(|piece| (piece.range.start.get(), piece.range.end.get())).collect()
}

/// Covers SYNTAX-092: the pieces are kept in the order of the text, the longer one first where two begin, each once and none empty.
#[test]
fn set_unnecessary_code_when_the_pieces_are_out_of_order_should_keep_each_once_in_order() {
    // Arrange
    let mut model = model();

    // Act
    model.set_unnecessary_code(pieces(&[(8, 13), (0, 3), (4, 4), (0, 7), (8, 13), (14, 99)]), model.version());

    // Assert
    assert_eq!(places(&model), [(0, 7), (0, 3), (8, 13)]);
}

/// Covers SYNTAX-088: several edits at once remove every piece that one of them touches, and move the others by those before them.
#[test]
fn change_text_when_several_places_change_should_remove_the_touched_pieces_and_move_the_others() {
    let cases = [
        ("before all of them", vec![(0..0, "ab")], vec![(6, 9), (10, 15), (16, 20)]),
        ("at the start of one and the end of another", vec![(4..4, "x"), (18..18, "y")], vec![(9, 14)]),
        ("a deletion that ends right before a piece", vec![(7..8, "")], vec![(13, 17)]),
        ("inside a piece", vec![(5..6, "")], vec![(7, 12), (13, 17)]),
        ("over all of them", vec![(3..18, "")], vec![]),
    ];
    for (case, edits, expected) in cases {
        let mut model = model();
        model.set_unnecessary_code(pieces(&[(4, 7), (8, 13), (14, 18)]), model.version());
        let edits = edits.into_iter().map(|(range, text)| TextEdit::new(bytes(range), text));

        // Act
        model.change_text(edits.collect(), "Test").expect("the edits fit the text");

        // Assert
        assert_eq!(places(&model), expected, "case: {case}");
    }
}

/// Covers SYNTAX-088: pieces found in an older text are moved to the current one, without those that were edited since, and never replace newer ones.
#[test]
fn set_unnecessary_code_when_the_text_has_changed_since_should_move_the_pieces_but_keep_newer_ones() {
    // Arrange
    let mut model = model();
    let old = model.version();
    model.change_text(vec![TextEdit::new(bytes(3..3), "s"), TextEdit::new(bytes(10..11), "")], "Test").expect("the edits fit the text");

    // Act
    model.set_unnecessary_code(pieces(&[(0, 3), (4, 7), (8, 13), (14, 18)]), old);

    // Assert
    assert_eq!(places(&model), [(5, 8), (14, 18)]);
    model.set_unnecessary_code(pieces(&[(0, 1)]), model.version());
    model.set_unnecessary_code(pieces(&[(4, 7)]), old);
    assert_eq!(places(&model), [(0, 1)], "an older answer took the place of a newer one");
}

/// A large change that is undone brings the text back that the pieces were found in, so they are there again where they belong.
#[test]
fn undo_when_a_change_moved_the_pieces_should_move_them_back() {
    // Arrange
    let mut model = model();
    model.set_unnecessary_code(pieces(&[(4, 7), (14, 18)]), model.version());
    model.insert_text("ab").expect("the text can be edited");
    assert_eq!(places(&model), [(6, 9), (16, 20)]);

    // Act
    model.undo().expect("the text can be edited");

    // Assert
    assert_eq!(places(&model), [(4, 7), (14, 18)]);
}
