//! Unit tests for [`compose_edits`].

use proptest::{collection, prelude::*};

use crate::{ByteOffset, TextBuffer, TextEdit, TextError, compose_edits};

/// Returns the edit that replaces the bytes from `start` to `end` with `text`.
fn replace(start: usize, end: usize, text: &str) -> TextEdit {
    TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), text)
}

/// A case of the table of compositions: its name, the changes that follow each other, and the edits they come to.
type CompositionCase = (&'static str, Vec<Vec<TextEdit>>, Vec<TextEdit>);

#[test]
fn compose_edits_when_changes_follow_each_other_should_return_what_they_do_together() {
    // Arrange
    let cases: [CompositionCase; 8] = [
        ("no change", vec![], vec![]),
        ("a change without edits", vec![vec![], vec![replace(1, 2, "x")], vec![]], vec![replace(1, 2, "x")]),
        ("a run of typing", vec![vec![replace(3, 3, "a")], vec![replace(4, 4, "b")], vec![replace(5, 5, "c")]], vec![replace(3, 3, "abc")]),
        ("typing taken back", vec![vec![replace(3, 3, "ab")], vec![replace(3, 5, "")]], vec![]),
        ("backspace over older text", vec![vec![replace(3, 3, "a")], vec![replace(1, 4, "")]], vec![replace(1, 3, "")]),
        (
            "two places",
            vec![vec![replace(1, 1, "a"), replace(5, 6, "")], vec![replace(0, 0, "b")]],
            vec![replace(0, 0, "b"), replace(1, 1, "a"), replace(5, 6, "")],
        ),
        ("inside an insertion", vec![vec![replace(2, 2, "ad")], vec![replace(3, 3, "bc")]], vec![replace(2, 2, "abcd")]),
        ("across an insertion", vec![vec![replace(2, 4, "xy")], vec![replace(1, 5, "z")]], vec![replace(1, 5, "z")]),
    ];

    for (case, changes, expected) in cases {
        // Act
        let composed = compose_edits(changes.iter().map(Vec::as_slice));

        // Assert
        assert_eq!(composed, Ok(expected), "case: {case}");
    }
}

#[test]
fn compose_edits_when_a_change_is_wrong_should_say_what_is_wrong() {
    // Arrange
    let at = ByteOffset::new;
    let cases = [
        ("an inverted range", vec![vec![TextEdit { range: at(3)..at(1), text: String::new() }]], TextError::InvertedRange { start: at(3), end: at(1) }),
        ("edits out of order", vec![vec![replace(4, 5, ""), replace(2, 3, "")]], TextError::OverlappingEdits { offset: at(2) }),
        (
            "an end inside an inserted character",
            vec![vec![replace(1, 1, "\u{e9}")], vec![replace(0, 2, "")]],
            TextError::NotCharacterBoundary { offset: at(2) },
        ),
    ];

    for (case, changes, expected) in cases {
        // Act
        let composed = compose_edits(changes.iter().map(Vec::as_slice));

        // Assert
        assert_eq!(composed, Err(expected), "case: {case}");
    }
}

proptest! {
    #[test]
    fn compose_edits_when_applied_at_once_should_leave_the_text_that_one_by_one_leaves(
        text in "[a-e\u{e9}\n]{0,30}",
        changes in collection::vec(collection::vec((0_usize..=1000, 0_usize..=1000, "[v-z\u{e8}\n]{0,4}"), 0..4), 0..12),
    ) {
        // Arrange
        let mut one_by_one = TextBuffer::new(&text);
        let mut at_once = TextBuffer::new(&text);
        let mut applied: Vec<Vec<TextEdit>> = Vec::new();
        for change in changes {
            let snapshot = one_by_one.snapshot();
            let place = |thousandths: usize| snapshot.floor_to_character(ByteOffset::new(snapshot.length().get() * thousandths / 1000));
            let mut ends: Vec<ByteOffset> = change.iter().flat_map(|(start, end, _)| [place(*start), place(*end)]).collect();
            ends.sort_unstable();
            let edits: Vec<TextEdit> =
                ends.as_chunks::<2>().0.iter().zip(&change).map(|([start, end], (_, _, new_text))| TextEdit::new(*start..*end, new_text.clone())).collect();
            one_by_one.apply(&edits).expect("the edits are valid");
            applied.push(edits);
        }

        // Act
        let composed = compose_edits(applied.iter().map(Vec::as_slice)).expect("the changes follow each other");
        let result = at_once.apply(&composed).map(|snapshot| snapshot.to_text());

        // Assert
        prop_assert_eq!(result, Ok(one_by_one.snapshot().to_text()));
    }
}
