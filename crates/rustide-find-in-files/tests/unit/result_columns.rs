//! Unit tests for what stands in the columns of the results.

use std::sync::atomic::AtomicBool;

use regex::Regex;

use super::{SHOWN_BEFORE_MATCH, group_text, shown_code};
use crate::{matching_lines::MatchingLines, search_result::SearchResult};

/// Returns the result of the only matching line of `text`, looking for `Total`.
fn result_of(text: &str) -> SearchResult {
    let pattern = Regex::new("Total").expect("the expression is valid");
    let lines = MatchingLines::find(text, &pattern, true, &AtomicBool::new(false)).expect("the search goes to its end");
    lines.results.into_iter().next().expect("the line matches")
}

/// Covers FINDFILES-033: each match is where it is filled, behind characters that the list writes in another way too.
#[test]
fn shown_code_when_the_line_is_short_should_show_all_of_it_with_its_matches() {
    // Act
    let (text, matches) = shown_code(&result_of("  é\u{2028}Total\u{85} = Total;"));

    // Assert
    assert_eq!(text, "é   Total   = Total;");
    assert_eq!(matches.iter().map(|found| text.get(found.clone())).collect::<Vec<_>>(), [Some("Total"), Some("Total")]);
}

/// Covers FINDFILES-041: a match far to the right can be seen without scrolling.
#[test]
fn shown_code_when_the_match_is_far_to_the_right_should_begin_shortly_before_it() {
    // Arrange
    let before = "ä".repeat(500);

    // Act
    let (text, matches) = shown_code(&result_of(&format!("{before}Total = Total;")));

    // Assert
    assert_eq!(text, format!("...{}Total = Total;", "ä".repeat(SHOWN_BEFORE_MATCH)));
    assert_eq!(matches.iter().map(|found| text.get(found.clone())).collect::<Vec<_>>(), [Some("Total"), Some("Total")]);
}

/// Covers FINDFILES-033: the number of matching lines stands behind the name.
#[test]
fn group_text_when_called_should_have_the_number_in_parentheses() {
    assert_eq!([group_text("Cart.cs", 3), group_text("", 2)], ["Cart.cs (3)", "(2)"]);
}
