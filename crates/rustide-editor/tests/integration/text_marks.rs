//! Integration tests for [`TextMarks`]: ranges of a text that are found again where they are after edits (AGENTS.md rule 25; QUICKFIND-014, QUICKFIND-018).

use std::{cell::Cell, ops::Range, sync::Arc};

use rustide_editor::TextMarks;
use rustide_text::{ByteOffset, TextBuffer, TextEdit, TextVersion};

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Returns `ranges` as pairs of numbers.
fn pairs(ranges: &[Range<ByteOffset>]) -> Vec<(usize, usize)> {
    ranges.iter().map(|each| (each.start.get(), each.end.get())).collect()
}

/// Returns the edit that puts `text` in place of what is from `start` to `end`.
fn edit((start, end): (usize, usize), text: &str) -> TextEdit {
    TextEdit { range: range(start, end), text: text.to_owned() }
}

/// Returns the marks of `marks` that touch `part` of the text of `buffer` as it is now.
fn touching(marks: &TextMarks, buffer: &TextBuffer, part: Range<ByteOffset>) -> Vec<(usize, usize)> {
    pairs(&marks.touching(part, |offset, bias| buffer.map_offset(offset, marks.version(), bias).unwrap_or_default()))
}

#[test]
fn touching_when_the_text_is_unchanged_should_give_the_marks_that_reach_into_the_part_in_order() {
    // Arrange
    let buffer = TextBuffer::new("cart cart cart cart");
    let version = buffer.snapshot().version();
    let marks = TextMarks::new(Arc::from([range(0, 4), range(5, 9), range(12, 12), range(15, 19)]), version).expect("the ranges are in order");
    let cases = [
        ("all of it", range(0, 19), vec![(0, 4), (5, 9), (12, 12), (15, 19)]),
        ("inside one", range(6, 7), vec![(5, 9)]),
        ("parts of two", range(3, 6), vec![(0, 4), (5, 9)]),
        ("an empty one", range(11, 14), vec![(12, 12)]),
        ("between two", range(10, 11), vec![]),
    ];

    for (case, part, expected) in cases {
        // Act
        let found = touching(&marks, &buffer, part);

        // Assert
        assert_eq!(found, expected, "{case}");
    }
    assert_eq!((marks.count(), marks.version()), (4, version));
}

#[test]
fn touching_when_there_are_no_marks_should_give_none() {
    // Arrange
    let buffer = TextBuffer::new("cart");
    let marks = TextMarks::new(Arc::from([]), buffer.snapshot().version()).expect("there is nothing out of order");

    // Act
    let found = touching(&marks, &buffer, range(0, 4));

    // Assert
    assert_eq!((found, marks.count()), (Vec::new(), 0));
}

/// Covers QUICKFIND-014 and QUICKFIND-018: each mark of "one two six" is where its text is after the edit.
#[test]
fn touching_when_the_text_was_edited_should_give_the_marks_where_they_are_now() {
    let cases = [
        ("text before them", edit((0, 0), "new "), vec![(4, 7), (8, 11), (12, 15)]),
        ("text at the start of the second", edit((4, 4), "x"), vec![(0, 3), (5, 8), (9, 12)]),
        ("text at the end of the second", edit((7, 7), "x"), vec![(0, 3), (4, 7), (9, 12)]),
        ("text inside the second", edit((5, 5), "xx"), vec![(0, 3), (4, 9), (10, 13)]),
        ("the second deleted", edit((4, 7), ""), vec![(0, 3), (5, 8)]),
        ("the second replaced", edit((4, 7), "other"), vec![(0, 3), (10, 13)]),
        ("more than the second deleted", edit((3, 8), ""), vec![(0, 3), (3, 6)]),
        ("a letter of the second deleted", edit((5, 6), ""), vec![(0, 3), (4, 6), (7, 10)]),
        ("the end of the first and the start of the second deleted", edit((2, 5), ""), vec![(0, 2), (2, 4), (5, 8)]),
        ("everything deleted", edit((0, 11), ""), vec![]),
    ];
    for (case, change, expected) in cases {
        // Arrange
        let mut buffer = TextBuffer::new("one two six");
        let marks = TextMarks::new(Arc::from([range(0, 3), range(4, 7), range(8, 11)]), buffer.snapshot().version()).expect("the ranges are in order");
        let length = buffer.apply(&[change]).expect("the edit fits the text").length();

        // Act
        let found = touching(&marks, &buffer, ByteOffset::new(0)..length);

        // Assert
        assert_eq!(found, expected, "{case}");
    }
}

/// Covers the edge case "an empty match" of specs/search/quick-find.md: a mark that was empty from the beginning is never gone and never turns inside out.
#[test]
fn touching_when_a_mark_was_empty_from_the_beginning_should_keep_it_as_one_place() {
    let cases = [
        ("text before it", edit((1, 1), "xx"), (5, 5)),
        ("text right at it", edit((3, 3), "xx"), (3, 3)),
        ("text behind it", edit((4, 4), "xx"), (3, 3)),
        ("text around it deleted", edit((2, 4), ""), (2, 2)),
        ("text before it deleted", edit((1, 3), ""), (1, 1)),
        ("text behind it deleted", edit((3, 5), ""), (3, 3)),
        ("text around it replaced by shorter text", edit((1, 5), "x"), (1, 1)),
    ];
    for (case, change, expected) in cases {
        // Arrange
        let mut buffer = TextBuffer::new("abcdef");
        let marks = TextMarks::new(Arc::from([range(3, 3)]), buffer.snapshot().version()).expect("one range is in order");
        let length = buffer.apply(&[change]).expect("the edit fits the text").length();

        // Act
        let found = touching(&marks, &buffer, ByteOffset::new(0)..length);

        // Assert
        assert_eq!(found, [expected], "{case}");
    }
}

#[test]
fn touching_when_there_were_many_edits_should_follow_all_of_them() {
    // Arrange
    let mut buffer = TextBuffer::new("one two");
    let marks = TextMarks::new(Arc::from([range(0, 3), range(4, 7)]), buffer.snapshot().version()).expect("the ranges are in order");
    for _ in 0..50 {
        buffer.apply(&[edit((3, 3), "-")]).expect("the edit fits the text");
        buffer.apply(&[edit((0, 0), "+")]).expect("the edit fits the text");
        buffer.apply(&[edit((0, 1), "")]).expect("the edit fits the text");
    }

    // Act
    let found = touching(&marks, &buffer, ByteOffset::new(0)..buffer.snapshot().length());

    // Assert
    assert_eq!(found, [(0, 3), (54, 57)]);
}

/// Covers AGENTS.md rule 46 for QUICKFIND-016: what an edit and the next drawing cost does not grow with the number of marks, which is counted, not timed.
#[test]
fn touching_when_there_are_a_million_marks_should_look_at_few_of_them() {
    // Arrange
    let count = 1_000_000;
    let ranges: Vec<Range<ByteOffset>> = (0..count).map(|index| range(index * 2, index * 2 + 1)).collect();
    let marks = TextMarks::new(Arc::from(ranges), TextVersion::default()).expect("the ranges are in order");
    let map_count = Cell::new(0_usize);
    let part = range(count, count + 20);

    // Act
    let found = marks.touching(part, |offset, _| {
        map_count.set(map_count.get() + 1);
        offset
    });

    // Assert
    assert!((10..=12).contains(&found.len()), "{found:?}");
    assert!(map_count.get() < 1_000, "{} offsets were mapped for {} marks", map_count.get(), found.len());
}

#[test]
fn new_when_the_ranges_are_no_list_of_marks_should_refuse_them() {
    let cases = [("out of order", vec![range(5, 6), range(1, 2)]), ("overlapping", vec![range(1, 4), range(3, 6)]), ("inside out", vec![range(4, 1)])];
    for (case, ranges) in cases {
        // Act
        let marks = TextMarks::new(Arc::from(ranges), TextVersion::default());

        // Assert
        assert!(marks.is_err(), "{case}: {marks:?}");
    }
}

#[test]
fn new_when_the_ranges_only_touch_should_take_them() {
    // Act
    let marks = TextMarks::new(Arc::from([range(0, 2), range(2, 4), range(4, 4)]), TextVersion::default());

    // Assert
    assert_eq!(marks.map(|taken| taken.count()), Ok(3));
}
