//! Unit tests for [`document_diagnostics`](super::document_diagnostics).

use rustide_host_protocol::{CodeDiagnostic, CodeDiagnosticSeverity, Utf16Offset};
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use super::document_diagnostics;

/// Returns an error with the `length` code units from `start` as its place.
fn error_at(start: u32, length: u32) -> CodeDiagnostic {
    CodeDiagnostic {
        start: Utf16Offset::new(start),
        length,
        id: "CS0103".to_owned(),
        severity: CodeDiagnosticSeverity::Error,
        message: "It is not there.".to_owned(),
        help_address: None,
    }
}

/// Covers DIAG-041: places become bytes, everything else is taken over, and the diagnostics are in order.
#[test]
fn document_diagnostics_when_they_fit_the_text_should_take_over_all_of_them_in_order() {
    // Arrange
    let snapshot = TextSnapshot::new("é𝄞 abc", TextVersion::new(1));
    let help = "https://example.com/CS0219".to_owned();
    let warning = CodeDiagnostic { id: "CS0219".to_owned(), severity: CodeDiagnosticSeverity::Warning, help_address: Some(help), ..error_at(4, 3) };
    let message = CodeDiagnostic { severity: CodeDiagnosticSeverity::Message, ..error_at(1, 2) };

    // Act
    let found = document_diagnostics(&snapshot, vec![warning, message, error_at(7, 0)], 3, true);

    // Assert
    let diagnostic = |start, end, severity, id: &str, help_address: Option<&str>| Diagnostic {
        range: ByteOffset::new(start)..ByteOffset::new(end),
        severity,
        id: id.into(),
        message: "It is not there.".into(),
        help_address: help_address.map(Into::into),
    };
    let diagnostics = vec![
        diagnostic(2, 6, DiagnosticSeverity::Message, "CS0103", None),
        diagnostic(7, 10, DiagnosticSeverity::Warning, "CS0219", Some("https://example.com/CS0219")),
        diagnostic(10, 10, DiagnosticSeverity::Error, "CS0103", None),
    ];
    assert_eq!(found, DocumentDiagnostics { diagnostics, omitted_count: 3, is_syntax_only: true });
}

/// Covers DIAG-042: the counts of what was left out do not overflow, and the first errors stay when there are too many.
#[test]
fn document_diagnostics_when_there_are_too_many_should_keep_the_first_and_count_the_others() {
    // Arrange
    let snapshot = TextSnapshot::new(&"a".repeat(2_000), TextVersion::new(1));
    let errors = (0..1_500).rev().map(|start| error_at(start, 1)).collect();

    // Act
    let found = document_diagnostics(&snapshot, errors, u32::MAX, false);

    // Assert
    assert_eq!(found.diagnostics.len(), 1_000);
    assert_eq!(found.diagnostics.last().map(|last| last.range.start), Some(ByteOffset::new(999)));
    assert_eq!(found.omitted_count, usize::try_from(u32::MAX).unwrap_or(usize::MAX).saturating_add(500));
}
