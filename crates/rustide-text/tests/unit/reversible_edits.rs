//! Unit tests for [`ReversibleEdits`] and [`apply_edits`].

use super::{ReversibleEdits, apply_edits};
use crate::{ByteOffset, TextEdit, TextError};

/// Returns the edit that puts `text` in place of the bytes from `start` to `end`.
fn edit(start: usize, end: usize, text: &str) -> TextEdit {
    TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), text)
}

#[test]
fn apply_edits_when_followed_by_the_inverse_should_give_the_text_again() {
    let cases = [
        ("no edits", "one", vec![], "one"),
        ("a longer and a shorter text", "a Total, Total.", vec![edit(2, 7, "new Total"), edit(9, 14, "")], "a new Total, ."),
        ("inserting only", "ab", vec![edit(0, 0, "x"), edit(1, 1, "y"), edit(2, 2, "z")], "xaybz"),
        ("edits that touch", "aabb", vec![edit(0, 2, "é"), edit(2, 4, "😀")], "é😀"),
        ("letters beyond ASCII", "é😀é", vec![edit(2, 6, "ü")], "éüé"),
        ("everything", "one\r\n", vec![edit(0, 5, "")], ""),
        ("an empty text", "", vec![edit(0, 0, "x")], "x"),
    ];

    for (case, before, edits, expected) in cases {
        // Act
        let after = apply_edits(before, &edits).expect("the edits fit");
        let reversible = ReversibleEdits::new(before, edits).expect("the edits fit");
        let taken_back = apply_edits(&after, reversible.inverse()).expect("the inverse fits");
        let reversed = reversible.clone().reversed();

        // Assert
        assert_eq!((after.as_str(), taken_back.as_str()), (expected, before), "{case}");
        assert_eq!((reversed.edits(), reversed.inverse()), (reversible.inverse(), reversible.edits()), "{case}");
    }
}

#[test]
fn apply_edits_when_the_edits_do_not_fit_should_say_why() {
    let cases = [
        (vec![edit(2, 1, "")], TextError::InvertedRange { start: ByteOffset::new(2), end: ByteOffset::new(1) }),
        (vec![edit(0, 9, "")], TextError::OutOfBounds { end: ByteOffset::new(9), length: ByteOffset::new(4) }),
        (vec![edit(0, 3, ""), edit(1, 4, "")], TextError::OverlappingEdits { offset: ByteOffset::new(1) }),
        (vec![edit(2, 4, "")], TextError::NotCharacterBoundary { offset: ByteOffset::new(2) }),
        (vec![edit(0, 2, "")], TextError::NotCharacterBoundary { offset: ByteOffset::new(2) }),
    ];

    for (edits, expected) in cases {
        // Act
        let outcomes = (apply_edits("aéb", &edits), ReversibleEdits::new("aéb", edits));

        // Assert
        assert_eq!(outcomes, (Err(expected.clone()), Err(expected)));
    }
}
