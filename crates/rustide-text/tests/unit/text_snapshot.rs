//! Unit tests for [`TextSnapshot`].

use std::{borrow::Cow, ops::Range};

use proptest::{collection, prelude::*, sample::select};

use crate::{ByteOffset, LineIndex, TextError, TextPosition, TextSnapshot, TextVersion};

/// Returns a snapshot of `text` at the first version.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

#[test]
fn line_text_when_lines_end_differently_should_leave_out_each_line_break() {
    // Arrange
    let text = snapshot("first\r\nsecond\nthird\rlast");

    // Act
    let lines: Vec<String> = (0..text.line_count()).filter_map(|line| text.line_text(LineIndex::new(line)).map(Cow::into_owned)).collect();

    // Assert
    assert_eq!(lines, ["first", "second", "third", "last"]);
    assert_eq!(text.line_text(LineIndex::new(4)), None);
}

#[test]
fn line_count_when_text_ends_with_a_line_break_should_count_the_empty_last_line() {
    // Arrange
    let cases = [("", 1), ("a", 1), ("a\n", 2), ("a\r\nb", 2), ("\n\n", 3)];

    for (text, expected) in cases {
        // Act
        let count = snapshot(text).line_count();

        // Assert
        assert_eq!(count, expected, "text: {text:?}");
    }
}

#[test]
fn line_start_and_line_end_when_called_should_bound_the_line_without_its_break() {
    // Arrange
    let text = snapshot("ab\r\ncd\n");

    // Act
    let bounds: Vec<_> = (0..4).map(|line| (text.line_start(LineIndex::new(line)), text.line_end(LineIndex::new(line)))).collect();

    // Assert
    assert_eq!(
        bounds,
        [
            (Some(ByteOffset::new(0)), Some(ByteOffset::new(2))),
            (Some(ByteOffset::new(4)), Some(ByteOffset::new(6))),
            (Some(ByteOffset::new(7)), Some(ByteOffset::new(7))),
            (None, None),
        ]
    );
    assert_eq!(text.line_length(LineIndex::new(1)), Some(ByteOffset::new(2)));
}

#[test]
fn position_of_and_offset_of_when_round_tripped_should_give_the_same_offset() {
    // Arrange
    let text = snapshot("a\u{e9}\nxyz");

    for offset in [0, 1, 3, 4, 5, 7] {
        // Act
        let position = text.position_of(ByteOffset::new(offset));
        let back = text.offset_of(position);

        // Assert
        assert_eq!(back, ByteOffset::new(offset), "position: {position:?}");
    }
}

#[test]
fn offset_of_when_the_position_is_outside_the_text_should_keep_it_inside() {
    // Arrange
    let text = snapshot("ab\n\u{e9}z");
    let cases = [
        (TextPosition::new(LineIndex::new(0), ByteOffset::new(10)), ByteOffset::new(2)),
        (TextPosition::new(LineIndex::new(9), ByteOffset::new(0)), ByteOffset::new(3)),
        (TextPosition::new(LineIndex::new(1), ByteOffset::new(1)), ByteOffset::new(3)),
    ];

    for (position, expected) in cases {
        // Act
        let offset = text.offset_of(position);

        // Assert
        assert_eq!(offset, expected, "position: {position:?}");
    }
}

#[test]
fn text_in_when_the_range_is_wrong_should_say_why() {
    // Arrange
    let text = snapshot("a\u{e9}b");
    let cases = [
        (ByteOffset::new(2)..ByteOffset::new(1), TextError::InvertedRange { start: ByteOffset::new(2), end: ByteOffset::new(1) }),
        (ByteOffset::new(0)..ByteOffset::new(9), TextError::OutOfBounds { end: ByteOffset::new(9), length: ByteOffset::new(4) }),
        (ByteOffset::new(0)..ByteOffset::new(2), TextError::NotCharacterBoundary { offset: ByteOffset::new(2) }),
    ];

    for (range, expected) in cases {
        // Act
        let result = text.text_in(range.clone());

        // Assert
        assert_eq!(result, Err(expected), "range: {range:?}");
    }
    assert_eq!(text.text_in(ByteOffset::new(1)..ByteOffset::new(3)).map(Cow::into_owned), Ok("\u{e9}".to_owned()));
}

#[test]
fn chars_after_and_chars_before_when_called_should_walk_away_from_the_offset() {
    // Arrange
    let text = snapshot("ab\u{e9}c");

    // Act
    let after: String = text.chars_after(ByteOffset::new(2)).collect();
    let before: String = text.chars_before(ByteOffset::new(4)).collect();
    let inside: String = text.chars_after(ByteOffset::new(3)).collect();

    // Assert
    assert_eq!(after, "\u{e9}c");
    assert_eq!(before, "\u{e9}ba");
    assert_eq!(inside, "");
    assert_eq!((text.character_after(ByteOffset::new(5)), text.character_before(ByteOffset::new(0))), (None, None));
}

#[test]
fn floor_to_character_when_inside_a_character_should_move_to_its_start() {
    // Arrange
    let text = snapshot("a\u{4e2d}b");

    // Act
    let floors: Vec<_> = [0, 1, 2, 3, 4, 5, 99].map(|offset| text.floor_to_character(ByteOffset::new(offset)).get()).to_vec();

    // Assert
    assert_eq!(floors, [0, 1, 1, 1, 4, 5, 5]);
}

#[test]
fn to_text_and_chunks_when_called_should_give_the_whole_text() {
    // Arrange
    let text = snapshot("one\ntwo");

    // Act
    let joined: String = text.chunks().collect();

    // Assert
    assert_eq!(joined, text.to_text());
    assert_eq!((text.length(), text.is_empty(), text.last_line()), (ByteOffset::new(7), false, LineIndex::new(1)));
}

#[test]
fn utf16_of_and_offset_of_utf16_when_text_has_wide_characters_should_convert_both_ways() {
    // Arrange
    let snapshot = TextSnapshot::new("a\u{e9}\u{1f600}b", TextVersion::default());

    // Act
    let units: Vec<usize> = [0, 1, 3, 7, 8, 99].map(|offset| snapshot.utf16_of(ByteOffset::new(offset))).to_vec();
    let offsets: Vec<usize> = [0, 1, 2, 3, 4, 5, 99].map(|count| snapshot.offset_of_utf16(count).get()).to_vec();

    // Assert
    assert_eq!(units, [0, 1, 2, 4, 5, 5]);
    assert_eq!(offsets, [0, 1, 3, 3, 7, 8, 8]);
    assert_eq!(snapshot.utf16_length(), 5);
}

/// Covers SELCOUNT-002.
#[test]
fn character_count_in_when_called_should_count_characters_and_stay_inside_the_text() {
    // Arrange
    let snapshot = snapshot("a\u{e9}\u{1f600}\r\nb");
    let cases = [
        ("everything", 0..10, 6),
        ("nothing", 3..3, 0),
        ("characters of several bytes", 1..7, 2),
        ("a line break of two characters", 7..9, 2),
        ("past the end", 9..99, 1),
        ("an end inside a character", 0..5, 2),
        ("an inverted range", Range { start: 7, end: 1 }, 0),
    ];

    for (case, range, expected) in cases {
        // Act
        let count = snapshot.character_count_in(ByteOffset::new(range.start)..ByteOffset::new(range.end));

        // Assert
        assert_eq!(count, expected, "{case}");
    }
}

#[test]
fn chunk_at_when_reading_on_from_each_piece_should_give_the_whole_text() {
    // Arrange
    let text: String = (0..10_000).map(|index| index.to_string() + " line \u{e9}\u{1f980}\n").collect();
    let snapshot = snapshot(&text);
    let length = snapshot.length();
    let mut joined = String::new();
    let mut offset = ByteOffset::new(0);
    let mut piece_count = 0_usize;

    for _ in 0..length.get() {
        if offset >= length {
            break;
        }

        // Act
        let piece = snapshot.chunk_at(offset);

        // Assert
        let (chunk, start) = piece.expect("an offset inside the text is in a piece");
        assert_eq!(start, offset, "the next piece starts where the previous one ended");
        assert!(!chunk.is_empty(), "a piece inside the text holds text");
        joined.push_str(chunk);
        offset = ByteOffset::new(start.get() + chunk.len());
        piece_count += 1;
    }
    assert_eq!(joined, text);
    assert!(piece_count > 1, "the text is long enough to be stored in several pieces");
}

#[test]
fn chunk_at_when_the_offset_is_inside_the_text_should_return_the_piece_holding_that_byte() {
    // Arrange
    let text: String = (0..10_000).map(|index| index.to_string() + " line \u{e9}\u{1f980}\n").collect();
    let snapshot = snapshot(&text);
    let inside_a_character = text.find('\u{1f980}').map_or(0, |index| index + 2);
    let offsets = [0, 1, inside_a_character, text.len() / 3, text.len() / 2, text.len() - 1];

    for offset in offsets {
        // Act
        let piece = snapshot.chunk_at(ByteOffset::new(offset));

        // Assert
        let (chunk, start) = piece.expect("an offset inside the text is in a piece");
        let end = start.get() + chunk.len();
        assert!(start.get() <= offset && offset < end, "offset {offset} is in the piece from {start} to {end}");
        assert_eq!(text.get(start.get()..end), Some(chunk), "the piece is the text from its start, at offset {offset}");
    }
}

#[test]
fn chunk_at_when_the_offset_is_the_end_should_return_the_last_piece() {
    // Arrange
    let cases = [("short text", "one\ntwo".to_owned()), ("long text", (0..10_000).map(|index| index.to_string() + " line\n").collect::<String>())];

    for (case, text) in cases {
        let snapshot = snapshot(&text);

        // Act
        let piece = snapshot.chunk_at(snapshot.length());

        // Assert
        let (chunk, start) = piece.expect("the end of the text is in the last piece");
        assert!(!chunk.is_empty(), "case: {case}");
        assert_eq!(start.get() + chunk.len(), text.len(), "case: {case}");
        assert_eq!(text.get(start.get()..), Some(chunk), "case: {case}");
    }
}

#[test]
fn chunk_at_when_the_offset_is_past_the_end_should_return_none() {
    // Arrange
    let snapshot = snapshot("one\ntwo");

    // Act
    let pieces = [8, 9, usize::MAX].map(|offset| snapshot.chunk_at(ByteOffset::new(offset)));

    // Assert
    assert_eq!(pieces, [None, None, None]);
}

#[test]
fn chunk_at_when_the_text_is_empty_should_return_no_text() {
    // Arrange
    let snapshot = snapshot("");

    // Act
    let piece = snapshot.chunk_at(ByteOffset::new(0));

    // Assert
    assert!(piece.is_none_or(|(chunk, start)| chunk.is_empty() && start == ByteOffset::new(0)), "unexpected piece: {piece:?}");
}

proptest! {
    #[test]
    fn line_texts_above_when_lines_end_differently_should_return_what_asking_for_each_line_returns(
        pieces in collection::vec(select(vec!["\n", "\r\n", "\r", "\u{b}", "text", "\u{e9}", "a longer piece of text on one line "]), 0..=400),
        line in 0_usize..=450,
    ) {
        // Arrange
        let text = snapshot(&pieces.concat());
        let expected: Vec<String> = (0..line.min(text.line_count())).rev().filter_map(|index| text.line_text(LineIndex::new(index)).map(Cow::into_owned)).collect();

        // Act
        let lines: Vec<String> = text.line_texts_above(LineIndex::new(line)).map(Cow::into_owned).collect();

        // Assert
        prop_assert_eq!(lines, expected);
    }
}

/// Covers COMPARE-111: clones and equal texts of one version are equal, and other texts and versions are not.
#[test]
fn at_version_when_called_should_share_the_text_and_have_that_version() {
    // Arrange
    let snapshot = TextSnapshot::new("one\ntwo\n", TextVersion::default());
    let version = snapshot.version().next();

    // Act
    let versioned = snapshot.clone().at_version(version);

    // Assert
    assert!(versioned.rope().is_instance(snapshot.rope()), "the text was copied");
    assert_eq!(versioned.version(), version);
}

#[test]
fn eq_when_the_text_or_the_version_differs_should_not_hold() {
    // Arrange
    let first = snapshot("one\ntwo");
    let later = TextVersion::default().next();

    // Act
    let equal = [first.clone(), snapshot("one\ntwo")].map(|other| first == other);
    let different = [snapshot("one\ntwp"), TextSnapshot::new("one\ntwo", later)].map(|other| first == other);

    // Assert
    assert_eq!((equal, different), ([true, true], [false, false]));
}
