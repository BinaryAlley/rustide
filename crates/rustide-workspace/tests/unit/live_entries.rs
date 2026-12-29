//! Unit tests for [`LiveEntries`](crate::live_entries::LiveEntries), through the list that has them.

use std::{path::Path, sync::Arc};

use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::{EntryPlace, EntrySources, ErrorList, ErrorListEntry, ErrorListEntryId, ErrorListSnapshot, LiveReport, Severity, SourcePosition};

/// The source of the entries of a build.
const BUILD: &str = "Build";

/// The open document.
const FILE: &str = "/shop/Program.cs";

/// Its text: line 1 and 2 have a word, line 3 is empty.
const TEXT: &str = "first\nsecond\n";

/// Returns an error with the code `code` and the message `message` at the bytes from `start` to `end`.
fn found(code: &str, message: &str, start: usize, end: usize) -> Diagnostic {
    Diagnostic {
        range: ByteOffset::new(start)..ByteOffset::new(end),
        severity: DiagnosticSeverity::Error,
        id: code.into(),
        message: message.into(),
        help_address: None,
    }
}

/// Returns what is told of [`TEXT`] when `diagnostics` were found in it, with everything about its meaning.
fn report(diagnostics: Vec<Diagnostic>) -> LiveReport {
    let found = DocumentDiagnostics { diagnostics, omitted_count: 0, is_syntax_only: false };
    LiveReport { snapshot: TextSnapshot::new(TEXT, TextVersion::default()), found: Arc::new(found), project: None }
}

/// Returns an error of a build with the code `code` in line `line` of `file`.
fn built(code: &str, file: &str, line: u32) -> ErrorListEntry {
    ErrorListEntry {
        severity: Severity::Error,
        code: Some(code.to_owned()),
        description: format!("{code} of the build"),
        project: None,
        place: Some(EntryPlace { path: file.into(), start: Some(SourcePosition { line, column: Some(1) }), end: None }),
        tool: None,
        help_address: None,
        explanation: None,
    }
}

/// Returns the source, the text and the line of each entry of `snapshot`.
fn shown(snapshot: &ErrorListSnapshot) -> Vec<(&str, &str, u32)> {
    let line_of = |entry: &ErrorListEntry| entry.place.as_ref().and_then(|place| place.start).map_or(0, |start| start.line);
    snapshot.entries().iter().map(|listed| (listed.source, listed.entry.description.as_str(), line_of(&listed.entry))).collect()
}

/// Returns the id of the entry of `snapshot` with the text `description`.
fn id_of(snapshot: &ErrorListSnapshot, description: &str) -> Option<ErrorListEntryId> {
    snapshot.entries().iter().find(|listed| listed.entry.description == description).map(|listed| listed.id)
}

/// Covers DIAG-050 and DIAG-051: an answer replaces the entries of its document and no others, also one at the empty end of the text.
#[test]
fn report_live_when_a_document_has_another_answer_should_replace_its_entries_only() {
    // Arrange
    let mut list = ErrorList::new();
    list.report_live(Path::new(FILE), &report(vec![found("CS0103", "old", 0, 5)]));
    list.report_live(Path::new("/shop/Other.cs"), &report(vec![found("CS0103", "other", 0, 5)]));

    // Act
    list.report_live(Path::new(FILE), &report(vec![found("CS1002", "second", 6, 12), found("CS1513", "at the end", 13, 13)]));

    // Assert
    let expected = [("Live Analysis", "other", 1), ("Live Analysis", "second", 2), ("Live Analysis", "at the end", 3)];
    assert_eq!(shown(&list.snapshot()), expected);
}

/// Covers DIAG-050: the entries found while typing are told apart from those of a build.
#[test]
fn is_live_when_an_entry_is_of_a_build_or_of_an_answer_should_hold_for_the_answer_only() {
    // Arrange
    let mut list = ErrorList::new();
    list.add(BUILD, built("CS0103", "/shop/Other.cs", 1));
    list.report_live(Path::new(FILE), &report(vec![found("CS1002", "live", 6, 12)]));

    // Act
    let snapshot = list.snapshot();

    // Assert
    let by_source: Vec<(&str, bool)> = snapshot.entries().iter().map(|listed| (listed.source, listed.is_live())).collect();
    assert_eq!(by_source.len(), 2);
    assert!(by_source.iter().all(|(source, is_live)| *is_live == (*source != BUILD)), "{by_source:?}");
}

/// Covers DIAG-051: a document tells its diagnostics after each edit, and when its entries are right already, no other list has to be made.
#[test]
fn report_live_when_the_entries_are_there_already_should_say_that_nothing_changed() {
    // Arrange
    let path = Path::new(FILE);
    let wrong = || vec![found("CS0103", "first", 0, 5)];
    let mut list = ErrorList::new();

    // Act
    let is_new = list.report_live(path, &report(wrong()));
    let is_changed_again = list.report_live(path, &report(wrong()));
    let has_grown = list.report_live(path, &report(vec![found("CS0103", "first", 0, 6)]));
    let is_only_syntax = LiveReport {
        found: Arc::new(DocumentDiagnostics { diagnostics: vec![found("CS0103", "first", 0, 6)], omitted_count: 0, is_syntax_only: true }),
        ..report(Vec::new())
    };
    let shows_build_again = list.report_live(path, &is_only_syntax);

    // Assert
    assert_eq!([is_new, is_changed_again, has_grown, shows_build_again], [true, false, true, true]);
}

/// Covers DIAG-051 and DIAG-054: closing the document takes its entries away and shows those of the build again.
#[test]
fn close_live_when_the_document_is_closed_should_show_the_entries_of_the_build_again() {
    // Arrange
    let mut list = ErrorList::new();
    list.add(BUILD, built("CS0103", FILE, 1));
    list.report_live(Path::new(FILE), &report(vec![found("CS1002", "live", 6, 12)]));
    let before: Vec<String> = shown(&list.snapshot()).iter().map(|(source, ..)| (*source).to_owned()).collect();

    // Act
    let was_known = list.close_live(Path::new(FILE));

    // Assert
    assert!(was_known);
    assert_eq!(before, ["Live Analysis"]);
    assert_eq!(shown(&list.snapshot()), [("Build", "CS0103 of the build", 1)]);
    assert!(!list.close_live(Path::new(FILE)), "a document is closed once");
}

/// Covers DIAG-052 and DIAG-053: which entries of a build give way.
#[test]
fn snapshot_when_a_build_and_an_answer_are_about_the_same_file_should_hide_what_is_out_of_date() {
    // Arrange
    let entries = [
        built("CS0103", FILE, 1),
        built("CS0246", FILE, 2),
        built("CA1822", FILE, 1),
        built("CSX1", FILE, 1),
        built("CS0103", "/shop/Other.cs", 1),
        ErrorListEntry { place: None, ..built("CS5001", FILE, 1) },
    ];
    let live = || report(vec![found("CS0103", "live", 0, 5)]);
    let only_syntax = LiveReport { found: Arc::new(DocumentDiagnostics { is_syntax_only: true, ..DocumentDiagnostics::clone(&live().found) }), ..live() };
    let cut_off = LiveReport { found: Arc::new(DocumentDiagnostics { omitted_count: 1, ..DocumentDiagnostics::clone(&live().found) }), ..live() };
    let others = ["CA1822 of the build", "CS0103 of the build", "CS5001 of the build", "CSX1 of the build", "live"];
    let with_the_second = ["CA1822 of the build", "CS0103 of the build", "CS0246 of the build", "CS5001 of the build", "CSX1 of the build", "live"];

    for (case, answer, expected) in
        [("with meaning", live(), &others[..]), ("only syntax", only_syntax, &with_the_second[..]), ("cut off", cut_off, &with_the_second[..])]
    {
        let mut list = ErrorList::new();
        for entry in &entries {
            list.add(BUILD, entry.clone());
        }
        list.report_live(Path::new(FILE), &answer);

        // Act
        let snapshot = list.snapshot();

        // Assert
        let mut texts: Vec<&str> = shown(&snapshot).into_iter().map(|(_, text, _)| text).collect();
        texts.sort_unstable();
        assert_eq!(texts, expected, "case: {case}");
        assert_eq!(snapshot.count(Severity::Error), expected.len(), "case: {case}");
    }
}

/// Covers DIAG-055: each choice shows its sources, and hides nothing of a build unless both are shown.
#[test]
fn show_sources_when_each_is_chosen_should_show_the_entries_of_those_only() {
    // Arrange
    let mut list = ErrorList::new();
    list.add(BUILD, built("CS0103", FILE, 1));
    list.report_live(Path::new(FILE), &report(vec![found("CS1002", "live", 6, 12)]));
    let (build, live) = (("Build", "CS0103 of the build", 1), ("Live Analysis", "live", 2));

    for (sources, expected) in [(EntrySources::BuildOnly, build), (EntrySources::LiveOnly, live), (EntrySources::BuildAndLive, live)] {
        // Act
        list.show_sources(sources);

        // Assert
        let snapshot = list.snapshot();
        assert_eq!(shown(&snapshot), [expected], "sources: {sources:?}");
        assert_eq!(snapshot.count(Severity::Error), 1, "sources: {sources:?}");
    }
}

/// Covers DIAG-056: an entry that is there again keeps its id, and so stays selected, also when it has moved or an equal one came or went.
#[test]
fn report_live_when_an_error_is_there_again_should_keep_the_id_of_its_entry() {
    // Arrange
    let mut list = ErrorList::new();
    list.report_live(Path::new(FILE), &report(vec![found("CS0103", "same", 0, 5), found("CS0103", "moving", 0, 5), found("CS0103", "same", 6, 12)]));
    let before = list.snapshot();
    let second = before.entries().iter().find(|listed| listed.entry.description == "same" && shown(&before)[2].2 == 2).map(|listed| listed.id);
    let on_line_2 = before.entries().last().map(|listed| listed.id);

    // Act
    list.report_live(Path::new(FILE), &report(vec![found("CS0103", "same", 6, 12), found("CS0103", "moving", 6, 12), found("CS0103", "new", 6, 12)]));

    // Assert
    let after = list.snapshot();
    assert!(second.is_some());
    assert_eq!(id_of(&after, "same"), on_line_2);
    assert_eq!(id_of(&after, "moving"), id_of(&before, "moving"));
    assert!(before.entry(id_of(&after, "new").expect("the new entry is listed")).is_none());
}

/// Covers DIAG-051: the places follow an edit until the next answer, and do not come back when edits are thrown away.
#[test]
fn map_through_edit_when_lines_are_inserted_above_should_move_the_entries_found_while_typing() {
    // Arrange
    let mut list = ErrorList::new();
    list.report_live(Path::new(FILE), &report(vec![found("CS0103", "live", 6, 12)]));
    let start = SourcePosition { line: 1, column: Some(1) };

    // Act
    list.map_through_edit(Path::new(FILE), start..start, SourcePosition { line: 3, column: Some(1) });

    // Assert
    assert_eq!(shown(&list.snapshot()), [("Live Analysis", "live", 4)]);
}

/// Covers DIAG-056 and ERRORLIST-041: the limit counts both sources, and what a build found is left out last.
#[test]
fn snapshot_when_there_are_too_many_entries_should_leave_out_those_found_while_typing_first() {
    // Arrange
    let mut list = ErrorList::with_limit(2);
    list.report_live(Path::new(FILE), &report(vec![found("CS0103", "first", 0, 5), found("CS0103", "second", 6, 12)]));
    list.add(BUILD, ErrorListEntry { severity: Severity::Message, ..built("IDE0001", "/shop/Other.cs", 1) });

    // Act
    let snapshot = list.snapshot();

    // Assert
    assert_eq!(shown(&snapshot), [("Live Analysis", "first", 1), ("Build", "IDE0001 of the build", 1)]);
    assert_eq!((snapshot.left_out_count(), snapshot.count(Severity::Error)), (1, 2));
}

/// Covers ERRORLIST-036: closing the solution empties the list, and which sources are shown stays.
#[test]
fn clear_when_a_source_was_chosen_should_keep_the_choice() {
    // Arrange
    let mut list = ErrorList::new();
    list.show_sources(EntrySources::BuildOnly);
    list.report_live(Path::new(FILE), &report(vec![found("CS0103", "before", 0, 5)]));

    // Act
    list.clear();

    // Assert
    list.report_live(Path::new(FILE), &report(vec![found("CS0103", "after", 0, 5)]));
    assert!(list.snapshot().entries().is_empty());
}

/// Covers DIAG-052 and DIAG-053: an edit brings no entry of the build back. What the answer hid stays hidden, and what both have said moves along on both
/// sides.
#[test]
fn map_through_edit_when_entries_of_a_build_are_hidden_should_keep_them_hidden() {
    // Arrange
    let mut list = ErrorList::new();
    list.add(BUILD, built("CS0246", FILE, 1));
    list.add(BUILD, built("CA1822", FILE, 2));
    list.report_live(Path::new(FILE), &report(vec![found("CA1822", "live", 6, 12)]));
    let start = SourcePosition { line: 1, column: Some(1) };

    // Act
    list.map_through_edit(Path::new(FILE), start..start, SourcePosition { line: 3, column: Some(1) });

    // Assert
    assert_eq!(shown(&list.snapshot()), [("Live Analysis", "live", 4)]);
}

/// Covers DIAG-052: a build that ends while somebody types reports an error at the line that it had when the build began, and it is still one entry.
#[test]
fn add_when_the_text_was_edited_during_the_build_should_hide_the_same_error() {
    // Arrange
    let mut list = ErrorList::new();
    list.begin_run(BUILD, 1);
    list.report_live(Path::new(FILE), &report(vec![found("CA1822", "live", 6, 12)]));
    let start = SourcePosition { line: 1, column: Some(1) };
    list.map_through_edit(Path::new(FILE), start..start, SourcePosition { line: 3, column: Some(1) });

    // Act
    list.add(BUILD, built("CA1822", FILE, 2));

    // Assert
    assert_eq!(shown(&list.snapshot()), [("Live Analysis", "live", 4)]);
}

/// Covers DIAG-052, DIAG-053 and ERRORLIST-033: where capitals do not count, a document that is spelled in another way than in the build is the same file.
/// The entries of the build follow its edits, give way to its answer, and are there again when it is closed.
#[cfg(windows)]
#[test]
fn map_through_edit_when_the_document_is_spelled_with_other_capitals_should_move_and_hide_the_entries_of_the_build() {
    // Arrange
    let document = Path::new("/Shop/PROGRAM.cs");
    let mut list = ErrorList::new();
    list.add(BUILD, built("CA1822", FILE, 2));
    list.add(BUILD, built("CS0246", FILE, 1));
    list.report_live(Path::new(FILE), &report(vec![found("CS1002", "older", 0, 5)]));
    list.report_live(document, &report(vec![found("CA1822", "live", 6, 12)]));
    let start = SourcePosition { line: 1, column: Some(1) };

    // Act
    list.map_through_edit(document, start..start, SourcePosition { line: 3, column: Some(1) });

    // Assert
    assert_eq!(shown(&list.snapshot()), [("Live Analysis", "live", 4)]);
    assert!(list.close_live(Path::new(FILE)), "the document is not known by its other spelling");
    assert_eq!(shown(&list.snapshot()), [("Build", "CS0246 of the build", 3), ("Build", "CA1822 of the build", 4)]);
}

/// Covers DIAG-051 and ERRORLIST-036: closing the solution takes away what builds have found, and leaves what is known of the documents that stay open.
#[test]
fn clear_when_a_document_stays_open_should_keep_its_entries_only() {
    // Arrange
    let mut list = ErrorList::new();
    list.add(BUILD, built("CS0103", "/shop/Other.cs", 1));
    list.report_live(Path::new(FILE), &report(vec![found("CS0103", "live", 0, 5)]));

    // Act
    list.clear();

    // Assert
    let snapshot = list.snapshot();
    assert_eq!(shown(&snapshot), [("Live Analysis", "live", 1)]);
    assert!(!snapshot.has_reports(), "the list still knows of a build");
}
