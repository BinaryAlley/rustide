//! Unit tests for [`JoinedLayout`].

use std::{ops::Range, sync::atomic::AtomicBool};

use proptest::prelude::*;
use rustide_text::{ByteOffset, ComparedSide, TextComparison, TextEdit, TextSnapshot, TextVersion, WhiteSpaceAtEnds};
use rustide_text_search::SearchedParts;

use crate::joined_layout::{JoinedLayout, TextPlace};

/// Returns the comparison of `left` and `right`.
fn comparison_of(left: &str, right: &str) -> TextComparison {
    let [left, right] = [left, right].map(|text| TextSnapshot::new(text, TextVersion::default()));
    TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nothing stops the comparison")
}

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

#[test]
fn new_when_texts_differ_should_put_removed_lines_first_and_equal_ones_in_once() {
    // Arrange
    let cases = [
        ("a line in each", "same\nold\nend\n", "same\nnew\nend\n", "same\nold\nnew\nend\n"),
        ("only removed", "same\nold\n", "same\n", "same\nold\n"),
        ("only added", "same\n", "same\nnew\n", "same\nnew\n"),
        ("removed at the top", "old\nsame\n", "same\n", "old\nsame\n"),
        ("equal", "same\nend", "same\nend", "same\nend"),
        ("no line break at the end of a removed line", "same\nold", "same\nnew", "same\nold\nnew"),
        ("no line break above a removed line", "same\nold", "same", "same\nold"),
        ("nothing left", "old", "", "old\n"),
        ("nothing before", "", "new", "\nnew"),
        ("both empty", "", "", ""),
    ];

    for (case, left, right, expected) in cases {
        // Act
        let (_, text) = JoinedLayout::new(&comparison_of(left, right));

        // Assert
        assert_eq!(text, expected, "{case}");
    }
}

#[test]
fn pieces_of_when_a_range_is_in_both_texts_should_return_the_part_in_each() {
    // Arrange
    let (layout, _) = JoinedLayout::new(&comparison_of("same\nold\nend\n", "same\nnew\nend\n"));
    let cases = [
        ("in the right text", range(0, 4), vec![(ComparedSide::Right, range(0, 4))]),
        ("a removed line", range(5, 9), vec![(ComparedSide::Left, range(5, 9))]),
        ("from the removed line on", range(6, 11), vec![(ComparedSide::Left, range(6, 9)), (ComparedSide::Right, range(5, 7))]),
        (
            "over the removed line",
            range(3, 10),
            vec![(ComparedSide::Right, range(3, 5)), (ComparedSide::Left, range(5, 9)), (ComparedSide::Right, range(5, 6))],
        ),
        ("empty in a removed line", range(6, 6), vec![(ComparedSide::Left, range(6, 6))]),
        ("empty below it", range(9, 9), vec![(ComparedSide::Right, range(5, 5))]),
    ];

    for (case, joined, expected) in cases {
        // Act
        let pieces: Vec<_> = layout.pieces_of(&joined).collect();

        // Assert
        assert_eq!(pieces, expected, "{case}");
    }
}

#[test]
fn edit_of_right_when_a_removed_line_is_touched_should_return_none() {
    // Arrange
    let (layout, _) = JoinedLayout::new(&comparison_of("same\nold", "same\nnew"));
    let cases = [
        ("above", range(0, 4), Some(range(0, 4))),
        ("below", range(9, 12), Some(range(5, 8))),
        ("removed", range(5, 8), None),
        ("into the removed line", range(2, 6), None),
        ("over the removed line", range(4, 10), None),
        ("the line break that only the joined text has", range(8, 9), None),
    ];

    for (case, joined, expected) in cases {
        // Act
        let edit = layout.edit_of_right(TextEdit::new(joined, "x".to_owned()));

        // Assert
        assert_eq!(edit.map(|made| made.range), expected, "{case}");
    }
}

#[test]
fn parts_when_removed_lines_are_inside_should_take_in_those_and_none_at_the_edges() {
    // Arrange
    let (layout, text) = JoinedLayout::new(&comparison_of("top\na\nmiddle\nb\nend\n", "a\nmiddle\nend\n"));

    // Act
    let parts = layout.parts(&SearchedParts::new([range(0, 13)]));

    // Assert
    let covered: Vec<_> = parts.ranges().iter().map(|part| text.get(part.start.get()..part.end.get())).collect();
    assert_eq!(covered, [Some("a\nmiddle\nb\nend\n")]);
}

#[test]
fn start_behind_when_removed_lines_follow_should_begin_with_them() {
    // Arrange
    let (layout, _) = JoinedLayout::new(&comparison_of("same\nold\nend\n", "same\nend\n"));

    // Act
    let behind = layout.start_behind(ByteOffset::new(5).into());

    // Assert
    assert_eq!(behind, ByteOffset::new(5));
    assert_eq!(layout.start_at(ByteOffset::new(5).into()), ByteOffset::new(9), "what begins there is below the removed line");
    assert_eq!(layout.start_at(TextPlace { side: ComparedSide::Left, offset: ByteOffset::new(6) }), ByteOffset::new(6));
}

proptest! {
    #[test]
    fn ends_of_when_a_place_is_in_the_joined_text_should_lead_back_to_it(left in "[ab\n]{0,24}", right in "[ab\n]{0,24}") {
        // Arrange
        let (layout, text) = JoinedLayout::new(&comparison_of(&left, &right));

        for offset in 0..=text.len() {
            // Act
            let [place, _] = layout.ends_of(&range(offset, offset));

            // Assert
            prop_assert_eq!(layout.start_at(place), ByteOffset::new(offset));
        }
    }
}
