//! Unit tests for [`SearchResult`].

use crate::{line_cursor::LineCursor, search_result::SearchResult};

/// Returns the result for the first line of `text`, whose matches are from the first to the second number of each of `matches`.
fn result(text: &str, matches: &[(usize, usize)]) -> SearchResult {
    let line = LineCursor::new(text);
    let mut found = SearchResult::new(&line, &(matches[0].0..matches[0].1));
    for (start, end) in &matches[1..] {
        found.add_match(&(*start..*end));
    }
    found
}

/// Returns where each highlight of `found` begins and ends.
fn highlights(found: &SearchResult) -> Vec<(usize, usize)> {
    found.highlights.iter().map(|highlight| (highlight.start, highlight.end)).collect()
}

/// Covers FINDFILES-041: near the end of a long line the part still has as many characters as can be shown, so that what is around the match is seen.
#[test]
fn new_when_the_match_is_at_the_end_of_a_long_line_should_fill_the_part_from_before_it() {
    // Arrange
    let line = format!("{}Total", "\u{e9}".repeat(30_000));

    // Act
    let found = result(&line, &[(60_000, 60_005)]);

    // Assert
    assert_eq!((found.text.chars().count(), found.is_cut), (10_000, true));
    assert_eq!(found.text.get(found.highlights[0].clone()), Some("Total"));
}

/// Covers FINDFILES-033 and FINDFILES-041: highlights stay inside the text that is shown.
#[test]
fn add_match_when_called_should_highlight_only_what_is_shown() {
    // Arrange
    let long = format!("Total{}", "y".repeat(20_000));
    let cases = [
        ("over the end of the line", "ab\ncd", vec![(0, 1), (1, 4)], vec![(0, 1), (1, 2)]),
        ("in the line break", "ab\ncd", vec![(2, 3)], vec![(2, 2)]),
        ("empty ones", "ab", vec![(0, 0), (1, 1), (2, 2)], vec![(0, 0), (1, 1), (2, 2)]),
        ("behind the part that is shown", long.as_str(), vec![(0, 5), (15_000, 15_001), (16_000, 16_000)], vec![(0, 5)]),
        ("over the end of that part", long.as_str(), vec![(0, 5), (9_000, 12_000)], vec![(0, 5), (9_000, 10_000)]),
        ("behind the indentation", "  ab", vec![(2, 3), (3, 4)], vec![(0, 1), (1, 2)]),
        ("in the indentation", "  ab", vec![(1, 2), (3, 4)], vec![(1, 2), (3, 4)]),
    ];

    for (case, text, matches, expected) in cases {
        // Act
        let found = result(text, &matches);

        // Assert
        assert_eq!(highlights(&found), expected, "{case}");
    }
}

#[test]
fn size_when_the_text_and_the_highlights_grow_should_grow_with_them() {
    // Act
    let sizes = [result("ab", &[(0, 1)]).size(), result("ab ab", &[(0, 1)]).size(), result("ab ab", &[(0, 1), (3, 4)]).size()];

    // Assert
    assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2], "{sizes:?}");
}
