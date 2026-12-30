//! Unit tests for what the language host's answer about using directives makes of a text.

use rustide_host_protocol::{DocumentChange, OrganizeUsingsAction, OrganizeUsingsOutcome, UsingsLeftUndone, Utf16Offset};
use rustide_language::{FormattedCode, ImportsLeftUndone, ImportsReport, LanguageServiceError, OrganizedImports};
use rustide_text::{ByteOffset, TextEdit, TextSnapshot, TextVersion};

use crate::organize_usings_answer::organized_imports;

/// A text whose offsets in bytes and in UTF-16 code units differ: the first directive is at byte 5 and unit 4.
const TEXT: &str = "//é\nusing B;\nusing A;\n";

/// Returns the change of the host that puts `text` in the place of the units from `start` to `end`.
fn change(start: u32, end: u32, text: &str) -> DocumentChange {
    DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), text: text.to_owned() }
}

/// Covers USINGS-041 and USINGS-042: edits that change code are taken, in bytes of the version asked about, with everything that is said about them. Errors
/// can keep some directives while others are removed.
#[test]
fn organized_imports_when_the_edits_fit_should_return_them_in_bytes_with_the_report() {
    // Arrange
    let snapshot = TextSnapshot::new(TEXT, TextVersion::new(4));
    let between = (UsingsLeftUndone::PreprocessorDirectives, ImportsLeftUndone::PreprocessorDirectives);
    let cases = [
        (1, vec![between]),
        (1, vec![(UsingsLeftUndone::Errors, ImportsLeftUndone::Errors)]),
        (2, vec![(UsingsLeftUndone::Errors, ImportsLeftUndone::Errors), between]),
        (0, vec![(UsingsLeftUndone::NoProject, ImportsLeftUndone::NoProject), between]),
        (0, vec![(UsingsLeftUndone::MissingReferences, ImportsLeftUndone::MissingReferences), between]),
        (0, vec![(UsingsLeftUndone::Errors, ImportsLeftUndone::Errors), between]),
        (0, vec![(UsingsLeftUndone::OtherProjects, ImportsLeftUndone::OtherProjects)]),
    ];

    for (removed_count, reasons) in cases {
        let (left_undone, expected): (Vec<_>, Vec<_>) = reasons.into_iter().unzip();
        let outcome = OrganizeUsingsOutcome::Organized { edits: vec![change(4, 22, "using A;\n")], removed_count, left_undone };

        // Act
        let organized = organized_imports(&snapshot, OrganizeUsingsAction::RemoveAndSort, outcome);

        // Assert
        let edits = vec![TextEdit::new(ByteOffset::new(5)..ByteOffset::new(23), "using A;\n")];
        let code = FormattedCode { version: TextVersion::new(4), edits };
        assert_eq!(organized, Ok(OrganizedImports { code, report: ImportsReport { removed_count, left_undone: expected } }));
    }
}

/// Covers USINGS-042 and USINGS-043: an answer whose parts cannot all be true is refused whole, though its edit would fit.
#[test]
fn organized_imports_when_the_answer_contradicts_itself_should_refuse_it() {
    // Arrange
    let snapshot = TextSnapshot::new(TEXT, TextVersion::new(4));
    let (sort, remove) = (OrganizeUsingsAction::Sort, OrganizeUsingsAction::RemoveAndSort);
    let (errors, between) = (UsingsLeftUndone::Errors, UsingsLeftUndone::PreprocessorDirectives);
    let cases = [
        ("sorting removed one", sort, 1, vec![]),
        ("sorting says why it removed none", sort, 0, vec![errors]),
        ("one was removed and none was", remove, 1, vec![UsingsLeftUndone::OtherProjects]),
        ("none was removed for two reasons", remove, 0, vec![UsingsLeftUndone::NoProject, errors]),
        ("a reason is there twice", remove, 0, vec![errors, errors]),
        ("the last reason is there twice", remove, 0, vec![between, between]),
        ("the reasons are in another order", remove, 0, vec![between, errors]),
    ];

    for (case, action, removed_count, left_undone) in cases {
        let outcome = OrganizeUsingsOutcome::Organized { edits: vec![change(4, 22, "using A;\n")], removed_count, left_undone };

        // Act
        let refused = organized_imports(&snapshot, action, outcome);

        // Assert
        assert!(matches!(&refused, Err(LanguageServiceError::Failed { message }) if message.contains("contradicts itself")), "{case}: {refused:?}");
    }
}

/// Covers USINGS-032: of a long message with several lines the first one is told, and a very long one is cut.
#[test]
fn organized_imports_when_the_host_failed_with_many_lines_should_tell_the_first() {
    // Arrange
    let snapshot = TextSnapshot::new(TEXT, TextVersion::new(4));
    let long = "a".repeat(20_000);

    for (message, is_cut) in [("broken\nat Program.Main".to_owned(), false), ("broken\r\nat Program.Main".to_owned(), false), (format!("{long}\n{long}"), true)]
    {
        // Act
        let failed = organized_imports(&snapshot, OrganizeUsingsAction::Sort, OrganizeUsingsOutcome::Failed { message });

        // Assert
        let Err(LanguageServiceError::Failed { message: told }) = failed else { panic!("the failure is told: {failed:?}") };
        assert!(!told.contains(['\r', '\n']) && told.len() < long.len(), "{told}");
        assert_eq!((told == "broken", told.ends_with('…')), (!is_cut, is_cut), "{told}");
    }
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
        let refused = organized_imports(&snapshot, OrganizeUsingsAction::RemoveAndSort, outcome);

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
    let cancelled = organized_imports(&snapshot, OrganizeUsingsAction::Sort, OrganizeUsingsOutcome::Cancelled);
    let failed = organized_imports(&snapshot, OrganizeUsingsAction::Sort, OrganizeUsingsOutcome::Failed { message: "broken".to_owned() });

    // Assert
    assert_eq!(cancelled, Err(LanguageServiceError::Outdated));
    assert_eq!(failed, Err(LanguageServiceError::Failed { message: "broken".to_owned() }));
}
