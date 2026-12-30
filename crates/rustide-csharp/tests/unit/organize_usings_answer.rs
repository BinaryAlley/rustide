//! Unit tests for what the language host's answer about using directives makes of a text.

use rustide_host_protocol::{DocumentChange, OrganizeUsingsOutcome, UsingsLeftUndone, Utf16Offset};
use rustide_language::{FormattedCode, ImportsLeftUndone, ImportsReport, LanguageServiceError, OrganizedImports};
use rustide_text::{ByteOffset, TextEdit, TextSnapshot, TextVersion};

use crate::organize_usings_answer::organized_imports;

/// A text whose offsets in bytes and in UTF-16 code units differ: the first directive is at byte 5 and unit 4.
const TEXT: &str = "//é\nusing B;\nusing A;\n";

/// Returns the change of the host that puts `text` in the place of the units from `start` to `end`.
fn change(start: u32, end: u32, text: &str) -> DocumentChange {
    DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), text: text.to_owned() }
}

/// Covers USINGS-041 and USINGS-042: edits that change code are taken, in bytes of the version asked about, with everything that is said about them.
#[test]
fn organized_imports_when_the_edits_fit_should_return_them_in_bytes_with_the_report() {
    // Arrange
    let snapshot = TextSnapshot::new(TEXT, TextVersion::new(4));
    let left_undone = vec![
        UsingsLeftUndone::NoProject,
        UsingsLeftUndone::MissingReferences,
        UsingsLeftUndone::Errors,
        UsingsLeftUndone::OtherProjects,
        UsingsLeftUndone::PreprocessorDirectives,
    ];
    let outcome = OrganizeUsingsOutcome::Organized { edits: vec![change(4, 22, "using A;\n")], removed_count: 1, left_undone };

    // Act
    let organized = organized_imports(&snapshot, outcome);

    // Assert
    let left_undone = vec![
        ImportsLeftUndone::NoProject,
        ImportsLeftUndone::MissingReferences,
        ImportsLeftUndone::Errors,
        ImportsLeftUndone::OtherProjects,
        ImportsLeftUndone::PreprocessorDirectives,
    ];
    let edits = vec![TextEdit::new(ByteOffset::new(5)..ByteOffset::new(23), "using A;\n")];
    let code = FormattedCode { version: TextVersion::new(4), edits };
    assert_eq!(organized, Ok(OrganizedImports { code, report: ImportsReport { removed_count: 1, left_undone } }));
}

/// Covers USINGS-043: one wrong edit is enough to refuse the answer, and the reason says where it is.
#[test]
fn organized_imports_when_an_edit_is_wrong_should_say_which() {
    // Arrange
    let snapshot = TextSnapshot::new(TEXT, TextVersion::new(4));
    let cases = [("behind the text", change(90, 91, ""), "90..91"), ("before the one before it", change(0, 0, "\n"), "0..0")];

    for (case, wrong, place) in cases {
        let outcome = OrganizeUsingsOutcome::Organized { edits: vec![change(4, 13, ""), wrong], removed_count: 1, left_undone: Vec::new() };

        // Act
        let refused = organized_imports(&snapshot, outcome);

        // Assert
        assert!(matches!(&refused, Err(LanguageServiceError::Failed { message }) if message.contains(place)), "{case}: {refused:?}");
    }
}

/// Covers USINGS-041.
#[test]
fn organized_imports_when_the_host_did_nothing_should_return_why() {
    // Arrange
    let snapshot = TextSnapshot::new(TEXT, TextVersion::new(4));

    // Act
    let cancelled = organized_imports(&snapshot, OrganizeUsingsOutcome::Cancelled);
    let failed = organized_imports(&snapshot, OrganizeUsingsOutcome::Failed { message: "broken".to_owned() });

    // Assert
    assert_eq!(cancelled, Err(LanguageServiceError::Outdated));
    assert_eq!(failed, Err(LanguageServiceError::Failed { message: "broken".to_owned() }));
}
