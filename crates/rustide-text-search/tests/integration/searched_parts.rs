//! Integration tests for [`SearchedParts`]: a search that is limited to parts of a text (QUICKFIND-034).

use std::{ops::Range, slice, sync::atomic::AtomicBool};

use rustide_text::{Bias, ByteOffset, TextBuffer, TextEdit, TextSnapshot, TextVersion};
use rustide_text_search::{ReplacementText, SearchedParts, SnapshotSearch, TextPattern, TextQuery};

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Returns the parts at `places`.
fn parts(places: &[(usize, usize)]) -> SearchedParts {
    SearchedParts::new(places.iter().map(|(start, end)| range(*start, *end)))
}

/// Parts are kept in order, without empty ones, and those that lie over each other are one.
#[test]
fn new_when_the_ranges_are_in_any_order_should_put_them_in_order() {
    for (places, expected, extent) in [
        (&[(9, 12), (1, 4)][..], "1-4,9-12", Some(range(1, 12))),
        (&[(1, 4), (3, 6), (6, 7), (8, 8)], "1-7", Some(range(1, 7))),
        (&[(3, 3)], "", None),
        (&[], "", None),
    ] {
        // Act
        let made = parts(places);

        // Assert
        assert_eq!((made.to_string(), made.extent(), made.is_empty()), (expected.to_owned(), extent.clone(), extent.is_none()), "{places:?}");
    }
}

/// A place counts only when one part has all of it. An empty one counts at both edges.
#[test]
fn contains_when_a_place_reaches_out_of_a_part_should_say_no() {
    // Arrange
    let made = parts(&[(2, 6), (10, 12)]);

    for (start, end, expected) in
        [(2, 6, true), (3, 4, true), (1, 3, false), (5, 7, false), (2, 2, true), (6, 6, true), (7, 8, false), (5, 11, false), (10, 12, true), (12, 13, false)]
    {
        // Act
        let is_inside = made.contains(&range(start, end));

        // Assert
        assert_eq!(is_inside, expected, "{start} to {end}");
    }
}

/// Covers QUICKFIND-034 and QUICKFIND-038: the parts keep to their text. What is typed at an edge stays outside, what takes the place of text there belongs to
/// it.
#[test]
fn moved_when_the_text_was_edited_should_keep_to_the_text() {
    for ((start, end), text, expected) in [
        ((0, 0), "ab", "6-10"),
        ((4, 4), "ab", "6-10"),
        ((5, 5), "ab", "4-10"),
        ((8, 8), "ab", "4-8"),
        ((4, 6), "wagon", "4-11"),
        ((4, 5), "wagon", "4-12"),
        ((6, 8), "wagon", "4-11"),
        ((2, 6), "", "2-4"),
        ((4, 8), "", ""),
        ((9, 10), "", "4-8"),
    ] {
        // Arrange
        let mut buffer = TextBuffer::new("0123456789ab");
        let before = buffer.version();
        buffer.apply(slice::from_ref(&TextEdit::new(range(start, end), text.to_owned()))).expect("the edit fits");

        // Act
        let moved = parts(&[(4, 8)]).moved(|place, bias| buffer.map_offset(place, before, bias).ok());

        // Assert
        assert_eq!(moved.map(|made| made.to_string()).as_deref(), Some(expected), "{start} to {end}: {text:?}");
    }
}

/// Without knowledge of a place nothing is known about the parts.
#[test]
fn moved_when_a_place_is_unknown_should_return_nothing() {
    // Act
    let moved = parts(&[(4, 8)]).moved(|place, bias| (bias == Bias::Left).then_some(place));

    // Assert
    assert_eq!(moved, None);
}

/// Covers QUICKFIND-034: the new texts of a replacement belong to the parts, also where they begin or end, and those of empty matches there.
#[test]
fn after_edits_when_matches_at_the_edges_were_replaced_should_have_the_new_texts() {
    let edit = |start, end, text: &str| TextEdit::new(range(start, end), text.to_owned());
    for (edits, expected) in [
        (vec![edit(2, 4, "wagon"), edit(6, 8, "wagon"), edit(12, 14, "")], "2-14,18-20"),
        (vec![edit(2, 2, "> "), edit(8, 8, "<")], "2-11,15-19"),
        (vec![edit(2, 8, ""), edit(12, 16, "")], ""),
        (Vec::new(), "2-8,12-16"),
    ] {
        // Act
        let after = parts(&[(2, 8), (12, 16)]).after_edits(&edits);

        // Assert
        assert_eq!(after.to_string(), expected, "{edits:?}");
    }
}

/// The text of the parts can be read again, and one that is none is refused.
#[test]
fn from_str_when_the_text_names_parts_should_return_them() {
    for (text, expected) in [
        ("7-27,30-35", Some(parts(&[(7, 27), (30, 35)]))),
        ("7-27", Some(parts(&[(7, 27)]))),
        ("", None),
        ("7", None),
        ("9-7", None),
        ("7-x", None),
        ("7-9,", None),
    ] {
        // Act
        let read = text.parse::<SearchedParts>();

        // Assert
        assert_eq!(read.as_ref().ok(), expected.as_ref(), "{text}: {read:?}");
        assert!(read.is_ok() || read.is_err_and(|message| message.contains(text)), "{text}");
    }
}

/// Covers QUICKFIND-019 and QUICKFIND-034: a search in parts of a text finds the matches of the whole text that are wholly inside them, and a replacement
/// replaces the same.
#[test]
fn within_when_a_search_is_limited_should_find_and_replace_only_what_is_wholly_inside() {
    let text = "cart 1\ncart 2 cart 3\ncart 4\n";
    for (searched, places, expected) in [
        ("cart", &[(7, 27)][..], &[(7, 11), (14, 18), (21, 25)][..]),
        ("cart", &[(8, 23)], &[(14, 18)]),
        ("cart", &[(0, 3), (7, 11), (21, 25)], &[(7, 11), (21, 25)]),
        ("^cart", &[(14, 27)], &[(21, 25)]),
        ("cart$", &[(7, 25)], &[]),
        ("^", &[(5, 7)], &[(7, 7)]),
        ("cart", &[], &[]),
    ] {
        // Arrange
        let query = TextQuery { text: searched.to_owned(), should_match_case: true, should_match_whole_word: false, should_use_expressions: true };
        let pattern = TextPattern::new(&query).expect("the pattern is valid");
        let limit = parts(places);
        let goes_on = AtomicBool::new(false);
        let search = SnapshotSearch::new(&pattern, TextSnapshot::new(text, TextVersion::default())).expect("the pattern compiles").within(Some(limit.clone()));
        let regex = pattern.compile().expect("the pattern compiles");
        let new_text = ReplacementText { text: "wagon".to_owned(), should_use_expressions: false, should_preserve_case: false }.for_pattern(&regex);

        // Act
        let found = search.matches(&goes_on).map(|matches| matches.ranges);
        let near = search.matches_near(range(0, text.len()), &goes_on);
        let edits = new_text.edits_within(text, &regex, Some(&limit), &goes_on);

        // Assert
        let wanted: Vec<Range<ByteOffset>> = expected.iter().map(|(start, end)| range(*start, *end)).collect();
        assert_eq!((found.as_ref(), near.as_ref()), (Some(&wanted), Some(&wanted)), "{searched} in {places:?}");
        let replaced = edits.and_then(Result::ok).map(|made| made.into_iter().map(|edit| edit.range).collect::<Vec<_>>());
        assert_eq!(replaced, Some(wanted), "{searched} in {places:?}");
    }
}
