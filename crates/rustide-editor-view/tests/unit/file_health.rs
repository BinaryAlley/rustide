//! Unit tests for the file health indicator: to which error or warning the arrows go (DIAG-062), and what its tooltip counts.

use std::ops::Range;

use rustide_language::{Diagnostic, DiagnosticSeverity};
use rustide_text::ByteOffset;

use super::{
    IssueDirection::{self, Next, Previous},
    counted, issue_from,
};

/// Returns a diagnostic of `severity` at the bytes `place`.
fn diagnostic(severity: DiagnosticSeverity, place: Range<usize>) -> Diagnostic {
    Diagnostic {
        range: ByteOffset::new(place.start)..ByteOffset::new(place.end),
        id: "CS0103".into(),
        severity,
        message: "This is wrong.".into(),
        help_address: None,
    }
}

/// Covers DIAG-062: errors and warnings are gone to in the order of the text and round at the ends, several at one place once, and messages never.
#[test]
fn issue_from_when_called_should_find_the_nearest_error_or_warning_in_the_direction() {
    let (error, warning, message) = (DiagnosticSeverity::Error, DiagnosticSeverity::Warning, DiagnosticSeverity::Message);
    let found = [diagnostic(message, 1..2), diagnostic(warning, 4..9), diagnostic(error, 4..6), diagnostic(warning, 12..12), diagnostic(message, 15..16)];
    let cases: [(&str, usize, IssueDirection, usize, DiagnosticSeverity); 8] = [
        ("from the beginning", 0, Next, 4, error),
        ("from the first", 4, Next, 12, warning),
        ("from inside the first", 5, Next, 12, warning),
        ("from the last", 12, Next, 4, error),
        ("back from the end", 20, Previous, 12, warning),
        ("back from the last", 12, Previous, 4, error),
        ("back from inside the first", 5, Previous, 4, error),
        ("back from the first", 4, Previous, 12, warning),
    ];
    for (case, caret, direction, place, severity) in cases {
        // Act
        let reached = issue_from(&found, ByteOffset::new(caret), direction);

        // Assert
        assert_eq!(reached, Some((ByteOffset::new(place), severity)), "case: {case}");
    }
}

/// Covers DIAG-062: with messages alone there is nothing to go to, and the only issue is gone to from where it is.
#[test]
fn issue_from_when_there_is_none_or_one_should_find_that() {
    // Arrange
    let messages = [diagnostic(DiagnosticSeverity::Message, 1..2)];
    let only = [diagnostic(DiagnosticSeverity::Error, 3..4)];

    for direction in [Next, Previous] {
        // Act
        let nothing = issue_from(&messages, ByteOffset::new(0), direction);
        let itself = issue_from(&only, ByteOffset::new(3), direction);

        // Assert
        assert_eq!((nothing, itself), (None, Some((ByteOffset::new(3), DiagnosticSeverity::Error))), "{direction:?}");
    }
}

/// Covers DIAG-061: the tooltip tells the numbers in words.
#[test]
fn counted_when_called_should_say_one_or_several() {
    // Act
    let words = [0, 1, 2].map(|count| counted(count, "error"));

    // Assert
    assert_eq!(words, ["0 errors", "1 error", "2 errors"]);
}
