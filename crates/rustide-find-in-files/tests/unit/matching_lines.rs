//! Unit tests for [`MatchingLines`].

use std::sync::atomic::AtomicBool;

use regex::Regex;
use rustide_text::ByteOffset;
use rustide_text_search::SearchedParts;

use crate::{matching_lines::MatchingLines, search_result::SearchResult};

/// Returns the lines of `text` that match `expression`.
fn lines(text: &str, expression: &str, should_keep_results: bool) -> Option<MatchingLines> {
    MatchingLines::find(text, &Regex::new(expression).ok()?, should_keep_results, &AtomicBool::new(false))
}

#[test]
fn find_when_results_are_not_kept_should_still_count_them() {
    // Act
    let kept = lines("ab ab\nab\n", "ab", true).expect("the search goes to its end");
    let counted = lines("ab ab\nab\n", "ab", false).expect("the search goes to its end");

    // Assert
    assert_eq!((kept.count, kept.results.len()), (2, 2));
    assert_eq!(kept.size, kept.results.iter().map(SearchResult::size).sum::<usize>());
    assert_eq!((counted.count, counted.results.len(), counted.size), (2, 0, 0));
}

/// Covers QUICKFIND-017: of a part of a text, only the matches wholly inside count, and what they look at around them is the whole text.
#[test]
fn find_within_when_matches_reach_out_of_the_parts_should_leave_them_out() {
    let parts = SearchedParts::new([1..6, 9..13].map(|place| ByteOffset::new(place.start)..ByteOffset::new(place.end)));
    for (expression, expected) in [("ab", vec![2, 3]), ("^ab", vec![2, 3]), ("ab$", vec![3]), ("ab\\nab", vec![])] {
        // Arrange
        let pattern = Regex::new(&format!("(?m){expression}")).expect("the expression is valid");

        // Act
        let found = MatchingLines::find_within("ab\nab ab\nab\nab", (&pattern, &parts), true, &AtomicBool::new(false)).expect("it goes to its end");
        let stopped = MatchingLines::find_within("ab\nab ab\nab\nab", (&pattern, &parts), true, &AtomicBool::new(true));

        // Assert
        assert_eq!(found.results.iter().map(|result| result.position.line).collect::<Vec<_>>(), expected, "{expression}");
        assert_eq!(stopped, None, "{expression}");
    }
}

/// Covers FINDFILES-021: one file can have so many matches that Stop has to work inside it.
#[test]
fn find_when_it_is_stopped_should_give_up() {
    // Arrange
    let pattern = Regex::new("ab").expect("the expression is valid");

    // Act
    let found = MatchingLines::find("ab", &pattern, true, &AtomicBool::new(true));

    // Assert
    assert_eq!(found, None);
}

/// Covers FINDFILES-041 as far as memory is concerned: long lines full of matches are counted, but not all are kept.
#[test]
fn find_when_the_lines_take_too_much_memory_should_keep_only_the_first() {
    // Arrange
    let line = format!("{}\n", "a".repeat(10_000));

    // Act
    let found = lines(&line.repeat(1_000), "a", true).expect("the search goes to its end");

    // Assert
    assert_eq!(found.count, 1_000);
    assert!(!found.results.is_empty() && found.results.len() < 1_000, "{} results are kept", found.results.len());
    assert!(found.size < 110_000_000, "they take {} bytes", found.size);
}
