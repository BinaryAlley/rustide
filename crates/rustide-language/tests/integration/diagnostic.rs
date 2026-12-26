//! Integration tests for [`Diagnostic`].

use rustide_language::{Diagnostic, DiagnosticSeverity};
use rustide_text::ByteOffset;

/// Returns a diagnostic called `id` that is as bad as `severity` says, from `start` to `end`.
fn diagnostic(start: usize, end: usize, severity: DiagnosticSeverity, id: &str) -> Diagnostic {
    Diagnostic { range: ByteOffset::new(start)..ByteOffset::new(end), severity, id: id.into(), message: "A message.".into(), help_address: None }
}

/// Covers DIAG-041: the diagnostics come in the order of the text; of two that start at the same place the longer is first, then the worse, then the one whose
/// id comes first. Each case has one that comes first although everything that counts less speaks for the other.
#[test]
fn order_when_diagnostics_differ_should_put_the_one_first_that_the_first_difference_says() {
    use DiagnosticSeverity::{Error, Message, Warning};
    // Arrange
    let cases = [
        ("the earlier one", diagnostic(3, 4, Message, "Z9"), diagnostic(4, 9, Error, "A1")),
        ("the longer one", diagnostic(3, 9, Message, "Z9"), diagnostic(3, 4, Error, "A1")),
        ("the longer one, not an empty one", diagnostic(3, 4, Message, "Z9"), diagnostic(3, 3, Error, "A1")),
        ("the error", diagnostic(3, 9, Error, "Z9"), diagnostic(3, 9, Warning, "A1")),
        ("the warning", diagnostic(3, 9, Warning, "Z9"), diagnostic(3, 9, Message, "A1")),
        ("the first id", diagnostic(3, 9, Error, "A1"), diagnostic(3, 9, Error, "A2")),
    ];

    for (case, first, second) in cases {
        // Act
        let is_first = first.order() < second.order();

        // Assert
        assert!(is_first, "case: {case}");
    }
}
