//! Integration tests for the kinds that the lines of [`OutputText`] have from their data (specs/build/output-coloring.md, OUTCOLOR-001 to OUTCOLOR-004).

use std::iter;

use rustide_workspace::{OutputEntry, OutputLimits, OutputLineKind, OutputMessage, OutputSnapshot, OutputText, Severity};

/// Returns the entry that a tool's plain `text` is written as.
fn plain(text: &str) -> OutputEntry {
    OutputEntry { text: text.to_owned(), project_number: None, message: None }
}

/// Returns the entry of a message that says `text` with `severity`.
fn message(text: &str, severity: Severity) -> OutputEntry {
    OutputEntry { message: Some(OutputMessage { severity, place: None }), ..plain(text) }
}

/// Returns the kind from data of every line of `snapshot`.
fn kinds(snapshot: &OutputSnapshot) -> Vec<Option<OutputLineKind>> {
    (0..snapshot.line_count()).filter_map(|index| snapshot.line(index)).map(|line| line.kind).collect()
}

/// Covers OUTCOLOR-003: every line of a message has the kind of its severity; other text has none, whatever it says.
#[test]
fn append_when_the_text_is_a_message_should_give_each_line_the_kind_of_its_severity() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());

    // Act
    output.append([
        message("broken\nbadly", Severity::Error),
        message("careful", Severity::Warning),
        message("by the way", Severity::Message),
        plain("error: 3 failed"),
    ]);

    // Assert
    let expected = [OutputLineKind::Error, OutputLineKind::Error, OutputLineKind::Warning, OutputLineKind::Information].map(Some);
    assert_eq!(kinds(&output.snapshot()), [&expected[..], &[None]].concat());
}

/// Covers OUTCOLOR-004: a feature gives its own lines the kind it wants, each line of the text, and its other lines keep theirs.
#[test]
fn append_as_when_a_kind_is_given_should_give_it_to_each_line_of_the_text() {
    // Arrange
    let output = OutputText::new(OutputLimits::default());
    let given = [
        OutputLineKind::BuildMessage,
        OutputLineKind::BuildText,
        OutputLineKind::Error,
        OutputLineKind::Warning,
        OutputLineKind::Information,
        OutputLineKind::FirstCustom,
        OutputLineKind::SecondCustom,
        OutputLineKind::ThirdCustom,
        OutputLineKind::FourthCustom,
    ];

    for kind in given {
        // Act
        output.append([plain("before")]);
        output.append_as(kind, [OutputEntry { project_number: Some(2), ..plain("one\ntwo") }]);

        // Assert
        let snapshot = output.snapshot();
        let last = kinds(&snapshot).split_off(snapshot.line_count() - 3);
        assert_eq!(last, [None, Some(kind), Some(kind)]);
        let line = snapshot.line(snapshot.line_count() - 1);
        assert_eq!(line.map(|found| (found.text, found.project_number)), Some(("2>two", Some(2))), "kind: {kind:?}");
    }
}

/// Covers OUTCOLOR-003 for OUTPUT-042: the line that says how many are missing is a warning, and the kinds of the others stay with them.
#[test]
fn append_when_old_lines_are_removed_should_make_the_line_that_says_so_a_warning() {
    // Arrange
    let output = OutputText::new(OutputLimits { maximum_line_count: 100, maximum_byte_count: usize::MAX });
    output.append(iter::repeat_n(plain("old"), 200));

    // Act
    output.append_as(OutputLineKind::BuildMessage, [plain("the last one")]);

    // Assert
    let snapshot = output.snapshot();
    assert!(snapshot.removed_line_count() > 0, "nothing was removed");
    let kinds = kinds(&snapshot);
    assert_eq!(kinds.first(), Some(&Some(OutputLineKind::Warning)));
    assert_eq!(kinds.last(), Some(&Some(OutputLineKind::BuildMessage)));
    assert!(kinds.iter().skip(1).rev().skip(1).all(Option::is_none), "kinds: {kinds:?}");
}
