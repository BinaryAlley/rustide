//! Unit tests for the file health indicator: to which error or warning the arrows go (DIAG-062), and what its tooltip counts.

use std::ops::Range;

use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::ByteOffset;

use super::{
    FileHealth, HAS_MORE,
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

/// Covers DIAG-042 and DIAG-061: a "+" stands behind each number that can be too small, and only then the tooltip says why. A file of which nothing is left
/// after an edit, while something was left out, is not said to be in order.
#[test]
fn new_when_diagnostics_were_left_out_should_mark_the_numbers_that_can_be_higher() {
    let (error, warning, message) = (DiagnosticSeverity::Error, DiagnosticSeverity::Warning, DiagnosticSeverity::Message);
    let cases = [
        ("nothing left out", vec![error, error, warning], 0, ["2", "1"], "2 errors and 1 warning in", false),
        ("errors alone", vec![error], 5, ["1+", "0+"], "1+ errors and 0+ warnings in", false),
        ("a warning too", vec![error, warning], 5, ["1", "1+"], "1 error and 1+ warnings in", false),
        ("messages left out", vec![error, message], 5, ["1", "0"], "1 error and 0 warnings in", false),
        ("messages alone", vec![message], 5, ["0", "0"], "0 errors and 0 warnings in", true),
        ("nothing left", vec![], 5, ["0+", "0+"], "0+ errors and 0+ warnings in", false),
    ];
    for (case, severities, omitted_count, numbers, words, is_in_order) in cases {
        // Arrange
        let diagnostics = severities.into_iter().map(|severity| diagnostic(severity, 0..1)).collect();
        let found = DocumentDiagnostics { diagnostics, omitted_count, is_syntax_only: false };

        // Act
        let health = FileHealth::new(&found, None);

        // Assert
        assert_eq!([health.errors, health.warnings].map(|count| count.to_string()), numbers, "case: {case}");
        let tooltip = health.tooltip();
        assert!(tooltip.starts_with(words), "case: {case}: {tooltip}");
        assert_eq!(tooltip.contains(HAS_MORE), numbers.iter().any(|number| number.ends_with('+')), "case: {case}: {tooltip}");
        assert_eq!(health.is_in_order(), is_in_order, "case: {case}");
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
