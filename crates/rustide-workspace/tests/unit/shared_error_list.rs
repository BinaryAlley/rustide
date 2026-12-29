//! Unit tests for [`SharedErrorList`].

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::{DocumentEdit, EntryPlace, EntrySources, ErrorListEntry, ErrorListSnapshot, LiveReport, Severity, SharedErrorList, SourcePosition};

/// The source of the entries.
const SOURCE: &str = "Build";

/// The file the entries are in.
const FILE: &str = "/shop/Customer.cs";

/// Returns an error in line `line` of [`FILE`].
fn entry(line: u32) -> ErrorListEntry {
    let position = SourcePosition { line, column: None };
    ErrorListEntry {
        severity: Severity::Error,
        code: None,
        description: "text".to_owned(),
        project: None,
        place: Some(EntryPlace { path: PathBuf::from(FILE), start: Some(position), end: Some(position) }),
        tool: None,
        help_address: None,
        explanation: None,
    }
}

/// Tells `list` that `count` lines were inserted at the top of `file`.
fn insert_lines(list: &SharedErrorList, file: &str, count: u32) {
    let start_of = |line: u32| SourcePosition { line: line + 1, column: Some(1) };
    list.map_through_edit(Path::new(file), DocumentEdit::replacing(start_of(0)..start_of(0), start_of(count)));
}

/// Returns the report of one error in the first line of a document.
fn live_report() -> LiveReport {
    let wrong = Diagnostic {
        range: ByteOffset::new(0)..ByteOffset::new(3),
        severity: DiagnosticSeverity::Error,
        id: "CS0103".into(),
        message: "live".into(),
        help_address: None,
    };
    let found = DocumentDiagnostics { diagnostics: vec![wrong], omitted_count: 0, is_syntax_only: false };
    LiveReport { snapshot: TextSnapshot::new("one\n", TextVersion::default()), found: Arc::new(found), project: None }
}

/// Returns the lines of the entries in `snapshot`.
fn lines(snapshot: &ErrorListSnapshot) -> Vec<u32> {
    snapshot.entries().iter().filter_map(|listed| Some(listed.entry.place.as_ref()?.start?.line)).collect()
}

/// Covers DIAG-055 and ERRORLIST-060: a snapshot tells whose entries it has, which are the earlier ones until the others are published, also once emptied.
#[test]
fn sources_when_others_were_chosen_should_be_the_earlier_ones_until_the_entries_are_published() {
    // Arrange
    let list = SharedErrorList::new();
    let chosen = EntrySources::LiveOnly;
    list.show_sources(chosen);

    // Act
    let before = list.snapshot().sources();
    list.publish_pending_changes();
    let after = list.snapshot().sources();
    list.clear();

    // Assert
    assert_eq!((before, after, list.snapshot().sources()), (EntrySources::default(), chosen, chosen));
}

/// Covers AGENTS.md rule 25: an edit counts for a run by when it was made, not by when the list hears of it.
#[test]
fn begin_run_when_an_edit_was_made_just_before_should_not_map_the_places_of_the_run_through_it() {
    // Arrange
    let list = SharedErrorList::new();
    list.begin_run(SOURCE, 1);
    insert_lines(&list, FILE, 10);

    // Act
    list.begin_run(SOURCE, 2);

    // Assert
    insert_lines(&list, FILE, 1);
    list.add(SOURCE, entry(5));
    insert_lines(&list, FILE, 1);
    list.publish();
    assert_eq!(lines(&list.snapshot()), [7]);
    assert!(!list.has_pending_changes());
}

/// Covers RESTORE-014 and AGENTS.md rule 25: a restore reads the files as they are when it begins, and is no build.
#[test]
fn begin_run_without_number_when_an_edit_was_made_just_before_should_not_map_the_places_of_the_run_through_it() {
    // Arrange
    let list = SharedErrorList::new();
    insert_lines(&list, FILE, 10);

    // Act
    list.begin_run_without_number(SOURCE);

    // Assert
    list.add(SOURCE, entry(5));
    list.publish();
    let snapshot = list.snapshot();
    assert_eq!((lines(&snapshot), snapshot.run_number()), (vec![5], None));
}

/// Covers ERRORLIST-033: an entry that is opened right after an edit is opened at its code, although the list does not show the edit yet.
#[test]
fn current_place_when_edits_are_pending_should_follow_them() {
    // Arrange
    let list = SharedErrorList::new();
    list.add(SOURCE, entry(5));
    list.publish();
    insert_lines(&list, FILE, 1);
    list.add(SOURCE, entry(90));
    insert_lines(&list, FILE, 2);
    insert_lines(&list, "/shop/Other.cs", 4);
    let snapshot = list.snapshot();
    let id = snapshot.entries().first().expect("one entry was published").id;

    // Act
    let place = list.current_place(id).expect("the entry has a place");

    // Assert
    let expected = Some(SourcePosition { line: 8, column: None });
    assert_eq!((place.start, place.end), (expected, expected));
    assert_eq!(lines(&snapshot), [5], "the entries shown do not follow before they are published");
    list.publish_pending_changes();
    assert_eq!(lines(&list.snapshot()), [8, 92]);
    assert_eq!(list.current_place(id), Some(place));
}

/// Covers BUILDBASE-030: typing in a document without entries publishes nothing.
#[test]
fn publish_pending_changes_when_no_entry_is_in_the_document_should_publish_nothing() {
    // Arrange
    let list = SharedErrorList::new();
    list.add(SOURCE, entry(5));
    list.publish();
    let changes = list.changes();
    changes.try_recv().expect("publishing signals");
    insert_lines(&list, "/shop/Other.cs", 1);

    // Act
    list.publish_pending_changes();

    // Assert
    assert!(changes.is_empty(), "a change was signalled");
    assert!(!list.has_pending_changes());
}

/// Covers ERRORLIST-033.
#[test]
fn forget_edits_when_a_document_was_closed_without_saving_should_put_its_entries_back() {
    // Arrange
    let list = SharedErrorList::default();
    list.add(SOURCE, entry(5));
    insert_lines(&list, FILE, 1);
    list.publish();
    let moved = lines(&list.snapshot());

    // Act
    list.forget_edits(Path::new(FILE));

    // Assert
    list.publish_pending_changes();
    assert_eq!((moved, lines(&list.snapshot())), (vec![6], vec![5]));
}

/// Covers ERRORLIST-036: a source that was about to publish when the solution was closed does not bring its entries back.
#[test]
fn clear_when_a_snapshot_is_being_made_should_keep_the_list_empty() {
    // Arrange
    let list = SharedErrorList::new();
    list.begin_run(SOURCE, 1);
    list.add(SOURCE, entry(5));
    list.publish();
    let mut back = list.shared.back.lock();
    list.take_over(&mut back);

    // Act
    let cleared = list.clear();

    // Assert
    list.put_in_front(&mut back);
    drop(back);
    assert_eq!((lines(&cleared), lines(&list.snapshot())), (vec![5], vec![]));
    list.publish_pending_changes();
    assert_eq!((lines(&list.snapshot()), list.snapshot().run_number()), (vec![], None));
}

/// Covers ERRORLIST-036 for a source that goes on after the solution was closed: what it adds then is not lost.
#[test]
fn add_when_the_list_was_just_emptied_should_keep_the_entry() {
    // Arrange
    let list = SharedErrorList::new();
    list.begin_run(SOURCE, 1);
    list.add(SOURCE, entry(5));
    list.publish();
    list.clear();

    // Act
    list.add(SOURCE, entry(6));

    // Assert
    list.publish();
    assert_eq!(lines(&list.snapshot()), [6]);
}

/// Covers ERRORLIST-033: the place of an entry is that of when the run began, or that of now when its source began none, also while an edit is pending.
#[test]
fn add_when_an_edit_is_pending_should_follow_it_only_if_the_run_began_before() {
    for (has_run, expected) in [(true, 6), (false, 5)] {
        // Arrange
        let list = SharedErrorList::new();
        if has_run {
            list.begin_run(SOURCE, 1);
        }
        insert_lines(&list, FILE, 1);

        // Act
        list.add(SOURCE, entry(5));

        // Assert
        list.publish();
        assert_eq!(lines(&list.snapshot()), [expected], "has run: {has_run}");
    }
}

/// Covers DIAG-051 and AGENTS.md rule 25: a report waits like every other change, and an edit made after it moves its entries.
#[test]
fn report_live_when_an_edit_was_made_after_it_should_move_its_entries() {
    // Arrange
    let list = SharedErrorList::new();
    insert_lines(&list, FILE, 10);

    // Act
    list.report_live(Path::new(FILE), Some(live_report()));

    // Assert
    assert!(list.has_pending_changes());
    insert_lines(&list, FILE, 2);
    list.publish();
    assert_eq!(lines(&list.snapshot()), [3]);
    list.report_live(Path::new(FILE), None);
    list.publish();
    assert_eq!(lines(&list.snapshot()), Vec::<u32>::new());
}

/// Covers DIAG-055 and ERRORLIST-036: the choice of the sources outlives that the list is emptied, also when it was not published yet.
#[test]
fn clear_when_a_choice_of_sources_waits_should_keep_it() {
    // Arrange
    let list = SharedErrorList::new();
    list.show_sources(EntrySources::BuildOnly);

    // Act
    list.clear();

    // Assert
    list.report_live(Path::new(FILE), Some(live_report()));
    list.publish();
    assert_eq!(lines(&list.snapshot()), Vec::<u32>::new());
}

/// Covers DIAG-051: what is known of documents that stay open comes back after the list was emptied, whether the list had heard of it by then or not, with
/// each edit counted once; and a document that was closed before stays away.
#[test]
fn clear_when_documents_are_open_should_keep_what_was_found_while_typing_in_them() {
    for (case, has_heard, is_closed, expected) in [("heard of", true, false, vec![2]), ("not heard of", false, false, vec![2]), ("closed", true, true, vec![])]
    {
        // Arrange
        let list = SharedErrorList::new();
        list.add(SOURCE, entry(5));
        list.report_live(Path::new(FILE), Some(live_report()));
        insert_lines(&list, FILE, 1);
        if has_heard {
            // The list knows the edit, but nothing was published yet.
            list.take_over(&mut list.shared.back.lock());
        }
        if is_closed {
            list.report_live(Path::new(FILE), None);
        }

        // Act
        list.clear();

        // Assert
        assert!(lines(&list.snapshot()).is_empty(), "case: {case}: the list is not empty at once");
        list.publish_pending_changes();
        assert_eq!(lines(&list.snapshot()), expected, "case: {case}");
        assert!(!list.has_pending_changes(), "case: {case}");
    }
}

/// Covers DIAG-052: the place of an entry follows the edits of its document at once, also where capitals do not count and the document has others.
#[cfg(windows)]
#[test]
fn current_place_when_the_document_is_spelled_with_other_capitals_should_follow_its_edits() {
    // Arrange
    let list = SharedErrorList::new();
    list.add(SOURCE, entry(5));
    list.publish();
    let id = list.snapshot().entries().first().map(|listed| listed.id).expect("the entry is listed");
    insert_lines(&list, "/SHOP/customer.cs", 2);

    // Act
    let place = list.current_place(id);

    // Assert
    assert_eq!(place.and_then(|known| known.start).map(|start| start.line), Some(7));
}
