//! Unit tests for [`BlockBrackets`](crate::block_brackets::BlockBrackets) and [`EarlierBrackets`]: where brackets are after edits (specs/editor/brackets.md).

use std::{ops::Range, sync::Arc};

use proptest::{collection, prelude::*};
use rustide_syntax::Classification;
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::{
    VersionedSpan,
    block_brackets::{EarlierBrackets, LineEdit},
    bracket_block::BracketBlock,
    classification_map::SpansOfLine,
};

/// An edit of a line: the bytes that go and how many come.
type Edit = (Range<usize>, usize);

/// A line that was edited: what the case is called, the edits, and where its three brackets are then.
type EditedLine = (&'static str, &'static [Edit], [Option<usize>; 3]);

/// Returns the brackets of a block with one line for each of `lines`, all of whose characters are punctuation, after `edits` of its second line.
fn edited(lines: &[&str], edits: &[Edit]) -> EarlierBrackets {
    let snapshot = TextSnapshot::new(&lines.join("\n"), TextVersion::default());
    let spans_of = |line: &&str| {
        let range = ByteOffset::default()..ByteOffset::new(line.len());
        let span = VersionedSpan { range, classification: Classification::PUNCTUATION, version: TextVersion::default() };
        SpansOfLine { spans: vec![span], answered: TextVersion::default() }
    };
    let spans: Vec<SpansOfLine> = lines.iter().map(spans_of).collect();
    let mut brackets = EarlierBrackets::new(Arc::new(BracketBlock::new(&spans, 0, &snapshot)));
    for (range, inserted) in edits.iter().cloned() {
        brackets.follow(LineEdit { line: 1, range, inserted });
    }
    brackets
}

/// Covers BRACKET-031: a bracket is found where the edits have moved it, and not when it was deleted. Other lines stay as they are.
#[test]
fn bracket_at_when_the_line_was_edited_should_find_the_bracket_where_it_is_now() {
    let cases: [EditedLine; 7] = [
        ("not edited", &[], [Some(0), Some(2), Some(4)]),
        ("inserted before all", &[(0..0, 3)], [Some(3), Some(5), Some(7)]),
        ("inserted behind the first", &[(1..1, 2)], [Some(0), Some(4), Some(6)]),
        ("the second one deleted", &[(2..3, 0)], [Some(0), None, Some(3)]),
        ("the second one replaced", &[(1..4, 5)], [Some(0), None, Some(6)]),
        ("typed and deleted again", &[(2..2, 1), (2..3, 0)], [Some(0), Some(2), Some(4)]),
        ("everything deleted", &[(0..5, 0)], [None, None, None]),
    ];
    for (case, edits, expected) in cases {
        // Arrange
        let earlier = edited(&["(", "(a(b)", ")"], edits);
        let brackets = earlier.brackets_from(7);

        // Act
        let found: Vec<(usize, usize)> = (0..20).filter_map(|offset| Some((brackets.bracket_at(1, offset)?.0, offset))).collect();

        // Assert: the brackets of the line have the indexes 1 to 3.
        let expected: Vec<(usize, usize)> = (1..).zip(expected).filter_map(|(index, offset)| Some((index, offset?))).collect();
        assert_eq!(found, expected, "case: {case}");
        assert_eq!((brackets.first_line, brackets.bracket_at(0, 0).map(|(index, _)| index)), (7, Some(0)), "case: {case}");
        for (index, offset) in found {
            assert_eq!(brackets.found.brackets.get(index).and_then(|bracket| brackets.place_of(*bracket)), Some(offset), "case: {case}");
        }
    }
}

/// Covers BRACKET-031: what was deleted since is in no part, so that a part has no more brackets than there are characters in view.
#[test]
fn kept_parts_when_much_was_deleted_in_view_should_leave_that_out() {
    // Arrange
    let line = "()".repeat(5_000);
    let earlier = edited(&["", &line], &[(100..9_900, 1)]);

    // Act
    let parts = earlier.brackets_from(0).kept_parts(1, 50..151);

    // Assert
    let found: Vec<Range<usize>> = parts.iter().map(|part| part.found.clone()).collect();
    assert_eq!(found, [50..100, 9_900..9_950]);
}

proptest! {
    /// Covers BRACKET-031: the parts of a line are those characters that a line of characters keeps when it is edited in the same way.
    #[test]
    fn kept_parts_when_the_edits_are_any_should_be_what_is_left(
        edits in collection::vec((0_usize..30, 0_usize..10, 0_usize..5), 0..6),
        first in 0_usize..30,
        count in 0_usize..30,
    ) {
        // Arrange
        let mut characters: Vec<Option<usize>> = (0..30).map(Some).collect();
        let mut made = Vec::new();
        for (start, removed, inserted) in edits {
            let start = start.min(characters.len());
            let range = start..(start + removed).min(characters.len());
            characters.splice(range.clone(), vec![None; inserted]);
            made.push((range, inserted));
        }
        let line = "x".repeat(30);
        let earlier = edited(&["", &line], &made);

        // Act
        let parts = earlier.brackets_from(0).kept_parts(1, first..first + count);

        // Assert
        let kept: Vec<(usize, usize)> = parts.iter().flat_map(|part| part.found.clone().map(|offset| (part.place_of(offset), offset))).filter(|(_, offset)| *offset < 30).collect();
        let expected: Vec<(usize, usize)> = (0..).zip(characters).skip(first).take(count).filter_map(|(now, offset)| Some((now, offset?))).collect();
        prop_assert_eq!(kept, expected);
    }
}
