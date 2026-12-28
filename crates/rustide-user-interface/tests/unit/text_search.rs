//! Unit tests for finding the text of a search box.

use std::ops::Range;

use crate::text_search::{contains_ignoring_capitals, matches_ignoring_capitals};

#[test]
fn contains_ignoring_capitals_when_texts_differ_in_capitals_should_find_the_text() {
    // Arrange
    let cases = [
        ("TODO: Weigh", "weigh", true),
        ("TODO: Weigh", "", true),
        ("TODO", "todos", false),
        ("", "a", false),
        ("Ärger vermeiden", "ärger", true),
        ("Ärger vermeiden", "vermeiden", true),
        ("Arger", "ärger", false),
        ("ÄRGER", "ärger", true),
    ];

    // Act
    let found = cases.map(|(text, needle, _)| contains_ignoring_capitals(text, needle));

    // Assert
    assert_eq!(found, cases.map(|(_, _, expected)| expected));
}

/// Covers ERRORLIST-022: every place of the text is found, once each, and in the bytes of the text as it is written.
#[test]
fn matches_ignoring_capitals_when_the_text_is_there_several_times_should_return_each_place() {
    // Arrange
    let cases: [(&str, &str, &[Range<usize>]); 7] = [
        ("Name of the name", "name", &[0..4, 12..16]),
        ("aaaa", "aa", &[0..2, 2..4]),
        ("Orders.cs", "", &[]),
        ("", "a", &[]),
        ("na", "name", &[]),
        ("ÄRGER, Ärger", "ärger", &[0..6, 8..14]),
        ("xÄyä", "ä", &[1..3, 4..6]),
    ];

    for (text, needle, expected) in cases {
        // Act
        let found = matches_ignoring_capitals(text, needle);

        // Assert
        assert_eq!(found, expected, "text: {text}, needle: {needle}");
    }
}
