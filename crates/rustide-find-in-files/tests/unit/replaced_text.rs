//! Unit tests for [`ReplacedText`].

use std::sync::atomic::AtomicBool;

use regex::Regex;
use rustide_text::apply_edits;
use rustide_text_search::{MAXIMUM_REPLACED_LENGTH as MAXIMUM_LENGTH, ReplacementText};

use crate::replaced_text::ReplacedText;

/// A text, the expression, the new text, what comes out, how many matches are replaced, and the lines that the results show.
type Case = (&'static str, &'static str, &'static str, &'static str, u64, &'static [(u32, &'static str)]);

/// Replaces the matches of `expression` in `text` by `new_text`, which can name groups.
fn replace(text: &str, expression: &str, new_text: &str, should_keep_results: bool) -> Option<Result<ReplacedText, String>> {
    let pattern = Regex::new(expression).ok()?;
    let replacement = ReplacementText { text: new_text.to_owned(), should_use_expressions: true, should_preserve_case: false }.for_pattern(&pattern);
    ReplacedText::new(text, (&pattern, &replacement), should_keep_results, &AtomicBool::new(false))
}

/// Covers FINDFILES-051, FINDFILES-054 and FINDFILES-056: the new text, the matches replaced, the lines that the new texts begin in and where they stand there.
#[test]
fn new_when_there_are_matches_should_return_the_text_and_its_changed_lines() {
    // Arrange
    let cases: [Case; 6] = [
        ("ab ab\nc\nab", "ab", "x", "x x\nc\nx", 3, &[(1, "x x"), (3, "x")]),
        ("ab\nab\n", "ab\n", "", "", 2, &[(1, "")]),
        ("a\nb", "a", "1\n2", "1\n2\nb", 1, &[(1, "1")]),
        ("a\r\nb", "b", "1\\n2", "a\r\n1\r\n2", 1, &[(2, "1")]),
        ("ab", "x*", "-", "-a-b-", 3, &[(1, "-a-b-")]),
        ("one two", "(\\w+) (\\w+)", "$2 $1", "two one", 1, &[(1, "two one")]),
    ];

    for (text, expression, new_text, expected, count, expected_lines) in cases {
        // Act
        let replaced = replace(text, expression, new_text, true).expect("nobody stops it").expect("the text can be replaced");

        // Assert
        let lines: Vec<(u32, &str)> = replaced.lines.results.iter().map(|line| (line.position.line, line.text.as_ref())).collect();
        assert_eq!((replaced.text.as_str(), replaced.count), (expected, count), "{expression} in {text:?}");
        assert_eq!(lines, expected_lines, "{expression} in {text:?}");
        assert_eq!(apply_edits(&replaced.text, replaced.change.inverse()).as_deref(), Ok(text), "{expression} in {text:?}");
    }
}

/// Covers FINDFILES-041: lines that are not kept are counted.
#[test]
fn new_when_results_are_not_kept_should_still_count_the_lines() {
    // Act
    let replaced = replace("ab\nab", "ab", "x", false).expect("nobody stops it").expect("the text can be replaced");

    // Assert
    assert_eq!((replaced.text.as_str(), replaced.lines.count, replaced.lines.results.len()), ("x\nx", 2, 0));
}

/// Covers FINDFILES-053: stopping it gives nothing, so that no half of it reaches a file.
#[test]
fn new_when_it_is_stopped_should_return_nothing() {
    // Arrange
    let pattern = Regex::new("ab").expect("the expression is valid");
    let replacement = ReplacementText { text: "x".to_owned(), should_use_expressions: false, should_preserve_case: false }.for_pattern(&pattern);

    // Act
    let replaced = ReplacedText::new("ab ab", (&pattern, &replacement), true, &AtomicBool::new(true));

    // Assert
    assert!(replaced.is_none());
}

/// Covers FINDFILES-057: a text that would grow beyond the limit is refused, and one that just fits is not.
#[test]
fn new_when_the_text_would_be_too_large_should_refuse_it() {
    // Arrange
    let new_text = "x".repeat(1_000_000);
    let matches = |count: usize| "a".repeat(count);

    // Act
    let fitting = replace(&matches(MAXIMUM_LENGTH / new_text.len()), "a", &new_text, false).expect("nobody stops it");
    let too_large = replace(&matches(MAXIMUM_LENGTH / new_text.len() + 1), "a", &new_text, false).expect("nobody stops it");
    let with_rest = replace(&format!("{}b", matches(MAXIMUM_LENGTH / new_text.len())), "a", &new_text, false).expect("nobody stops it");

    // Assert
    assert_eq!(fitting.map(|replaced| replaced.text.len()), Ok(MAXIMUM_LENGTH));
    assert!(too_large.is_err_and(|reason| reason.contains("64 MB")));
    assert!(with_rest.is_err_and(|reason| reason.contains("64 MB")));
}
