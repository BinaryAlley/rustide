//! Unit tests for the lines that an entry of the Error List is shown on (ERRORLIST-004, ERRORLIST-029).

use super::{ErrorListEntry, MORE_LINES, MOST_CHARACTERS, MOST_LINES};
use crate::Severity;

/// Returns an entry that says `description` and came with `explanation`.
fn entry(description: &str, explanation: Option<&str>) -> ErrorListEntry {
    ErrorListEntry {
        severity: Severity::Warning,
        code: None,
        description: description.to_owned(),
        project: None,
        place: None,
        tool: None,
        help_address: None,
        explanation: explanation.map(str::to_owned),
    }
}

/// Covers ERRORLIST-004: every kind of line break begins a new line, an empty line between others stays, and so do the spaces at the beginning of a line. White
/// space at the end and empty lines at the beginning are left out. There is always a line.
#[test]
fn description_lines_when_a_text_is_given_should_be_its_lines() {
    let long = "x".repeat(MOST_CHARACTERS * 2);
    let cases: [(&str, &[&str]); 8] = [
        ("", &[""]),
        (" \r\n\n", &[""]),
        ("broken", &["broken"]),
        ("broken\r\n\r\n", &["broken"]),
        ("\n\r\nbroken", &["broken"]),
        ("one\r\ntwo\rthree\n\n    four  \n\n", &["one", "two", "three", "", "    four"]),
        ("line\u{2028}separator", &["line\u{2028}separator"]),
        ("\u{e4}\n\u{1f980}", &["\u{e4}", "\u{1f980}"]),
    ];
    for (text, expected) in cases {
        // Arrange
        let said = entry(text, None);

        // Act
        let lines = said.description_lines();

        // Assert
        assert_eq!(lines, expected, "text: {text:?}");
        assert_eq!(said.further_line_count(), expected.len() - 1, "text: {text:?}");
    }
    assert_eq!(entry(&long, None).description_lines().len(), 1, "a long line is one line");
}

/// Covers ERRORLIST-004: of a text that never ends only the beginning is shown, and the line below it says that there is more. Exactly as many lines as are
/// shown need no such line.
#[test]
fn description_lines_when_there_are_very_many_should_say_that_there_are_more() {
    let just_fits = vec!["line"; MOST_LINES].join("\n");
    let too_many = "line\n".repeat(MOST_LINES * 3) + "end";
    let too_long = format!("first\n{}", "\u{1f980}".repeat(MOST_CHARACTERS));
    for (name, text, count, has_more) in
        [("just fits", just_fits, MOST_LINES, false), ("too many lines", too_many, MOST_LINES + 1, true), ("too many characters", too_long, 3, true)]
    {
        // Arrange
        let said = entry(&text, None);

        // Act
        let lines = said.description_lines();

        // Assert
        assert_eq!((lines.len(), lines.last() == Some(&MORE_LINES)), (count, has_more), "case: {name}");
        assert_eq!(said.further_line_count(), count - 1, "case: {name}");
    }
}

/// Covers ERRORLIST-029: only an explanation that says something is one, and it keeps its lines. What the description says does not matter.
#[test]
fn explanation_lines_when_there_is_none_should_be_empty() {
    let cases: [(Option<&str>, &[&str]); 5] =
        [(None, &[]), (Some(""), &[]), (Some(" \n "), &[]), (Some("Why it matters."), &["Why it matters."]), (Some("Why.\nHow."), &["Why.", "How."])];
    for (explanation, expected) in cases {
        // Arrange
        let said = entry("several\nlines", explanation);

        // Act
        let lines = said.explanation_lines();

        // Assert
        assert_eq!((lines.as_slice(), said.has_explanation()), (expected, !expected.is_empty()), "explanation: {explanation:?}");
    }
}
