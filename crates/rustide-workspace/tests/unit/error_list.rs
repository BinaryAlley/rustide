//! Unit tests for [`ErrorList`].

use std::path::{Path, PathBuf};

use crate::{EarlierEntries, EntryPlace, EntryProject, ErrorList, ErrorListEntry, ErrorListEntryId, ErrorListSnapshot, Severity, SourcePosition};

/// The source of the entries.
const SOURCE: &str = "Build";

/// The file the entries are in.
const FILE: &str = "/shop/Customer.cs";

/// The file of the project the entries belong to.
const PROJECT: &str = "/shop/Core.csproj";

/// Returns an entry of `severity` in line `line` of [`FILE`].
fn entry(severity: Severity, line: u32) -> ErrorListEntry {
    ErrorListEntry {
        severity,
        code: None,
        description: "text".to_owned(),
        project: Some(EntryProject { path: PathBuf::from(PROJECT), name: "Core".to_owned() }),
        place: Some(EntryPlace { path: PathBuf::from(FILE), start: Some(SourcePosition { line, column: Some(1) }), end: None }),
        tool: None,
        help_address: None,
        explanation: None,
    }
}

/// Tells `list` that `count` lines were inserted at the top of [`FILE`].
fn insert_lines(list: &mut ErrorList, count: u32) {
    let start_of = |line: u32| SourcePosition { line: line + 1, column: Some(1) };
    list.map_through_edit(Path::new(FILE), start_of(0)..start_of(0), start_of(count));
}

/// Returns the lines of the entries in `snapshot`.
fn lines(snapshot: &ErrorListSnapshot) -> Vec<Option<u32>> {
    snapshot.entries().iter().map(|listed| Some(listed.entry.place.as_ref()?.start?.line)).collect()
}

/// Covers RESTORE-014: a restore replaces its own entries and is no build.
#[test]
fn begin_run_without_number_when_a_build_ran_should_leave_the_build_alone() {
    // Arrange
    let mut list = ErrorList::new();
    list.begin_run(SOURCE, 7);
    list.add(SOURCE, entry(Severity::Error, 5));
    insert_lines(&mut list, 2);

    // Act
    list.begin_run_without_number("Packages");
    list.add("Packages", entry(Severity::Error, 20));

    // Assert
    let snapshot = list.snapshot();
    assert_eq!((lines(&snapshot), snapshot.run_number()), (vec![Some(7), Some(20)], Some(7)));
}

/// Covers ERRORLIST-033: the edits of a document that was closed without saving are gone, also for what is reported later.
#[test]
fn forget_edits_when_called_should_put_entries_back_to_where_they_were_reported() {
    // Arrange
    let mut list = ErrorList::new();
    list.begin_run(SOURCE, 1);
    list.add(SOURCE, entry(Severity::Error, 5));
    insert_lines(&mut list, 2);
    let moved = lines(&list.snapshot());

    // Act
    let has_moved = list.forget_edits(Path::new(FILE));

    // Assert
    list.add(SOURCE, entry(Severity::Error, 9));
    assert_eq!((moved, has_moved), (vec![Some(7)], true));
    assert_eq!(lines(&list.snapshot()), [Some(5), Some(9)]);
    assert!(!list.forget_edits(Path::new(FILE)), "nothing is left to forget");
}

/// Covers ERRORLIST-033 and ERRORLIST-034: an error reported at the same line as before the edits is in other code now, so it is shown where it was reported
/// last.
#[test]
fn add_when_an_entry_moved_by_edits_is_reported_where_it_was_first_should_show_it_there() {
    // Arrange
    let mut list = ErrorList::new();
    list.begin_run(SOURCE, 1);
    list.add(SOURCE, entry(Severity::Error, 5));
    insert_lines(&mut list, 2);
    list.begin_run(SOURCE, 2);

    // Act
    list.add(SOURCE, entry(Severity::Error, 5));

    // Assert
    assert_eq!(lines(&list.snapshot()), [Some(5)]);
}

/// Covers ERRORLIST-031 and ERRORLIST-041: entries that were only counted are replaced like the others.
#[test]
fn finish_project_when_entries_were_left_out_should_count_those_of_the_new_run_only() {
    // Arrange
    let mut list = ErrorList::with_limit(1);
    list.begin_run(SOURCE, 1);
    for line in 1..=3 {
        list.add(SOURCE, entry(Severity::Error, line));
        list.add(SOURCE, entry(Severity::Warning, line));
    }
    list.begin_run(SOURCE, 2);

    // Act
    list.finish_project(SOURCE, Path::new(PROJECT), EarlierEntries::KeepWarnings);
    let warnings_kept = list.snapshot();
    list.finish_project(SOURCE, Path::new(PROJECT), EarlierEntries::Remove);
    let all_removed = list.snapshot();

    // Assert
    let counts = |snapshot: &ErrorListSnapshot| (snapshot.count(Severity::Error), snapshot.count(Severity::Warning));
    assert_eq!((counts(&warnings_kept), counts(&all_removed)), ((0, 3), (0, 0)));
}

#[test]
fn snapshot_when_entries_have_every_severity_should_find_them_by_severity_and_id() {
    // Arrange
    let mut list = ErrorList::new();
    for (severity, count) in [(Severity::Message, 3), (Severity::Error, 1), (Severity::Warning, 2)] {
        (1..=count).for_each(|line| list.add(SOURCE, entry(severity, line)));
    }

    // Act
    let snapshot = list.snapshot();

    // Assert
    assert_eq!([Severity::Error, Severity::Warning, Severity::Message].map(|severity| snapshot.range(severity)), [0..1, 1..3, 3..6]);
    for listed in snapshot.entries() {
        assert_eq!(snapshot.entry(listed.id).map(|found| &found.entry), Some(&listed.entry));
    }
    assert!(snapshot.entry(ErrorListEntryId::new(u64::MAX)).is_none());
}

/// Covers ERRORLIST-005: a run that only began says nothing about the solution; one that added an entry, finished a project or ended does.
#[test]
fn has_reports_when_a_run_reports_should_be_true_until_the_list_is_cleared() {
    // Arrange
    type Report = fn(&mut ErrorList);
    let reports: [(&str, Report); 3] = [
        ("an entry", |list| list.add(SOURCE, entry(Severity::Error, 1))),
        ("a project", |list| list.finish_project(SOURCE, Path::new(PROJECT), EarlierEntries::Remove)),
        ("the end", ErrorList::finish_run),
    ];
    for (name, report) in reports {
        let mut list = ErrorList::new();
        list.begin_run(SOURCE, 1);
        let at_begin = list.snapshot().has_reports();

        // Act
        report(&mut list);

        // Assert
        let reported = list.snapshot().has_reports();
        list.begin_run(SOURCE, 2);
        let in_next_run = list.snapshot().has_reports();
        list.clear();
        assert_eq!((at_begin, reported, in_next_run, list.snapshot().has_reports()), (false, true, true, false), "{name}");
    }
}

#[test]
fn position_when_an_entry_is_listed_should_return_where_it_is() {
    // Arrange
    let mut list = ErrorList::new();
    list.begin_run(SOURCE, 1);
    for (severity, line) in [(Severity::Message, 1), (Severity::Error, 9), (Severity::Warning, 2), (Severity::Error, 3)] {
        list.add(SOURCE, entry(severity, line));
    }

    // Act
    let snapshot = list.snapshot();

    // Assert
    let positions: Vec<Option<usize>> = snapshot.entries().iter().map(|listed| snapshot.position(listed.id)).collect();
    assert_eq!(positions, [Some(0), Some(1), Some(2), Some(3)]);
    assert_eq!(snapshot.position(ErrorListEntryId::new(99)), None);
}
