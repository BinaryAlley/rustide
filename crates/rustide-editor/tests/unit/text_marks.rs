//! Unit tests for [`TextMarks`]: going from mark to mark without looking at all of them, and what many marks that are gone cost.

use std::{cell::Cell, ops::Range, sync::Arc};

use rustide_text::{Bias, ByteOffset, TextVersion};

use crate::TextMarks;

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Returns the marks `ranges`.
fn marks(ranges: impl IntoIterator<Item = Range<ByteOffset>>) -> TextMarks {
    TextMarks::new(ranges.into_iter().collect(), TextVersion::default()).expect("the ranges are in order")
}

#[test]
fn first_from_when_marks_follow_should_give_the_first_that_begins_there() {
    let marks = marks([range(0, 4), range(4, 4), range(6, 9), range(12, 15)]);
    let cases = [
        ("the start", 0, Some(range(0, 4))),
        ("inside a mark", 2, Some(range(4, 4))),
        ("at an empty one", 4, Some(range(4, 4))),
        ("at the end of a mark", 9, Some(range(12, 15))),
        ("behind the last one", 13, None),
        ("outside the text", usize::MAX, None),
    ];
    for (case, offset, expected) in cases {
        // Act
        let found = marks.first_from(ByteOffset::new(offset), |place, _| place);

        // Assert
        assert_eq!(found, expected, "{case}");
    }
}

#[test]
fn first_from_when_all_of_a_million_marks_were_replaced_one_by_one_should_look_at_few() {
    // Arrange
    let marks = marks((0..1_000_000).map(|index| range(index * 2, index * 2 + 1)));
    let map_count = Cell::new(0_usize);
    let replaced = |place: ByteOffset, bias: Bias| {
        map_count.set(map_count.get() + 1);
        // The first half of every two bytes was replaced by another text.
        let start = place.get() / 2 * 2;
        ByteOffset::new(if place.get() > start || bias == Bias::Right { start + 1 } else { start })
    };

    // Act
    let found = marks.first_from(ByteOffset::default(), replaced);

    // Assert
    assert_eq!(found, None);
    assert!(map_count.get() < 1_000, "{} offsets were mapped", map_count.get());
}

/// Covers AGENTS.md rule 46: all marks of a text that was deleted at once are in one place, and are passed at once.
#[test]
fn touching_when_a_million_marks_have_come_to_one_place_should_look_at_few() {
    for (case, width, expected) in [("marks with a text are gone", 1, vec![]), ("empty ones are one", 0, vec![range(0, 0)])] {
        // Arrange
        let marks = marks((0..1_000_000).map(|index| range(index * 2, index * 2 + width)));
        let map_count = Cell::new(0_usize);

        // Act
        let found = marks.touching(range(0, 10), |_, _| {
            map_count.set(map_count.get() + 1);
            ByteOffset::default()
        });

        // Assert
        assert_eq!(found, expected, "{case}");
        assert!(map_count.get() < 1_000, "{case}: {} offsets were mapped", map_count.get());
    }
}

#[test]
fn touching_when_empty_marks_stand_between_others_that_are_gone_should_still_give_their_place() {
    // Arrange
    let marks = marks([range(0, 2), range(3, 3), range(4, 6), range(8, 9)]);

    // Act
    let found = marks.touching(range(0, 10), |offset, _| ByteOffset::new(offset.get().saturating_sub(7)));

    // Assert
    assert_eq!(found, [range(0, 0), range(1, 2)]);
}

#[test]
fn first_from_when_there_are_no_marks_should_give_none() {
    // Arrange
    let marks = TextMarks::new(Arc::from([]), TextVersion::default()).expect("nothing is out of order");

    // Act
    let found = marks.first_from(ByteOffset::default(), |place, _| place);

    // Assert
    assert_eq!((found, marks.count()), (None, 0));
}

/// Covers QUICKFIND-014: the selected match has only its own color in the text, and the same mark as the others in the scroll bar.
#[test]
fn leaving_out_when_a_mark_is_named_should_take_it_out_of_the_text_only() {
    // Arrange
    let all = marks([range(0, 4), range(6, 9), range(12, 15)]);
    let cases = [(None, vec![range(0, 4), range(6, 9), range(12, 15)]), (Some(1), vec![range(0, 4), range(12, 15)]), (Some(2), vec![range(0, 4), range(6, 9)])];

    for (index, expected) in cases {
        // Act
        let left = all.leaving_out(index);

        // Assert
        assert_eq!(left.touching(range(0, 20), |place, _| place), expected, "{index:?}");
        assert_eq!((left.count(), left.first_from(ByteOffset::new(5), |place, _| place)), (3, Some(range(6, 9))), "{index:?}");
    }
}
