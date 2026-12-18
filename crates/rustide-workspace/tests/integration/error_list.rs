//! Integration tests for [`ErrorList`].

use std::path::{Path, PathBuf};

use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_workspace::{EarlierEntries, EntryPlace, EntryProject, ErrorList, ErrorListEntry, ErrorListSnapshot, Severity, SourcePosition};

/// The source of the entries a build reports.
const BUILD: &str = "Build";

/// Another source, as errors found while typing will be one day (ERRORLIST-050).
const OTHER: &str = "Other";

/// The file most entries are in.
const FILE: &str = "/shop/Customer.cs";

/// Returns the project `name`.
fn project(name: &str) -> EntryProject {
    EntryProject { path: PathBuf::from(format!("/shop/{name}/{name}.csproj")), name: name.to_owned() }
}

/// Returns an error of the project `Core` with the text `description` in line `line` of [`FILE`], column 5.
fn error(description: &str, line: u32) -> ErrorListEntry {
    let place = EntryPlace { path: PathBuf::from(FILE), start: Some(SourcePosition { line, column: Some(5) }), end: None };
    ErrorListEntry {
        severity: Severity::Error,
        code: Some("CS0103".to_owned()),
        description: description.to_owned(),
        project: Some(project("Core")),
        place: Some(place),
        tool: None,
        help_address: None,
    }
}

/// Returns an entry with the text `description` that belongs to no file and no project.
fn homeless(description: &str) -> ErrorListEntry {
    ErrorListEntry { project: None, place: None, ..error(description, 1) }
}

/// Returns the descriptions in `snapshot`, in the order shown.
fn descriptions(snapshot: &ErrorListSnapshot) -> Vec<&str> {
    snapshot.entries().iter().map(|shown| shown.entry.description.as_str()).collect()
}

/// Returns where the only entry of `list` is.
fn only_line(list: &ErrorList) -> Option<SourcePosition> {
    let snapshot = list.snapshot();
    let [shown] = snapshot.entries() else { return None };
    shown.entry.place.as_ref().and_then(|place| place.start)
}

/// Returns the position in line `line`, counted from 0, at the byte `offset`.
fn at(line: usize, offset: usize) -> TextPosition {
    TextPosition::new(LineIndex::new(line), ByteOffset::new(offset))
}

/// Covers ERRORLIST-015, and the edge case of entries without a file or project: errors, warnings, messages; inside each by project, file and line as a number.
#[test]
fn add_when_entries_arrive_in_any_order_should_show_them_in_the_first_order() {
    // Arrange
    let in_file = |description: &str, project_name: &str, file: &str, line: u32| ErrorListEntry {
        project: Some(project(project_name)),
        place: Some(EntryPlace { path: PathBuf::from(file), start: Some(SourcePosition { line, column: Some(1) }), end: None }),
        ..error(description, line)
    };
    let expected = ["no project", "core, a, 9", "core, a, 10", "core, b, 1", "web, a, 1", "warning", "message"];
    let entries = [
        homeless("no project"),
        in_file("core, a, 9", "core", "/shop/a.cs", 9),
        in_file("core, a, 10", "Core", "/shop/a.cs", 10),
        in_file("core, b, 1", "Core", "/shop/b.cs", 1),
        in_file("web, a, 1", "Web", "/shop/a.cs", 1),
        ErrorListEntry { severity: Severity::Warning, ..homeless("warning") },
        ErrorListEntry { severity: Severity::Message, ..homeless("message") },
    ];

    for order in [[0, 1, 2, 3, 4, 5, 6], [6, 5, 4, 3, 2, 1, 0], [3, 6, 0, 4, 2, 5, 1]] {
        let mut list = ErrorList::new();

        for index in order {
            // Act
            list.add(BUILD, entries[index].clone());
        }

        // Assert
        assert_eq!(descriptions(&list.snapshot()), expected, "order: {order:?}");
    }
}

/// Covers ERRORLIST-034: equal in severity, code, text, file, place and project is one entry; anything different is another.
#[test]
fn add_when_the_same_error_is_reported_again_should_keep_one_entry() {
    // Arrange
    let mut list = ErrorList::new();
    let other_project = ErrorListEntry { project: Some(project("Web")), ..error("missing", 3) };
    let different = [
        ErrorListEntry { severity: Severity::Warning, ..error("missing", 3) },
        ErrorListEntry { code: None, ..error("missing", 3) },
        error("another text", 3),
        error("missing", 4),
        other_project,
    ];

    // Act
    for entry in [error("missing", 3), error("missing", 3)].into_iter().chain(different.clone()).chain(different) {
        list.add(BUILD, entry);
    }

    // Assert
    let snapshot = list.snapshot();
    assert_eq!(snapshot.entries().len(), 6);
    assert_eq!((snapshot.count(Severity::Error), snapshot.count(Severity::Warning), snapshot.count(Severity::Message)), (5, 1, 0));
}

/// Covers ERRORLIST-031: what a new run does with the entries of the one before, project by project.
#[test]
fn finish_project_when_a_new_run_reports_should_replace_that_projects_earlier_entries() {
    // Arrange
    let warning =
        |description: &str, name: &str, line: u32| ErrorListEntry { severity: Severity::Warning, project: Some(project(name)), ..error(description, line) };
    let mut list = ErrorList::new();
    list.begin_run(BUILD, 1);
    for entry in
        [homeless("old, no project"), error("old error", 1), warning("old core", "Core", 1), warning("old web", "Web", 1), warning("old tools", "Tools", 1)]
    {
        list.add(BUILD, entry);
    }

    // Act
    list.begin_run(BUILD, 2);
    let at_start = list.snapshot();
    list.add(BUILD, warning("new core", "Core", 2));
    let while_core_runs = list.snapshot();
    list.finish_project(BUILD, &project("Core").path, EarlierEntries::Remove);
    list.finish_project(BUILD, &project("Web").path, EarlierEntries::KeepWarnings);
    let at_end = list.snapshot();

    // Assert
    assert_eq!(descriptions(&at_start), ["old error", "old core", "old tools", "old web"]);
    assert_eq!(descriptions(&while_core_runs), ["old error", "old core", "new core", "old tools", "old web"]);
    assert_eq!(descriptions(&at_end), ["new core", "old tools", "old web"]);
    assert_eq!((at_start.run_number(), at_end.run_number()), (Some(2), Some(2)));
}

/// Covers ERRORLIST-031 for a project that was not compiled again: its warnings still hold, but an error of a run before does not.
#[test]
fn finish_project_when_the_project_was_not_compiled_should_keep_earlier_warnings_and_messages_only() {
    // Arrange
    let mut list = ErrorList::new();
    list.begin_run(BUILD, 1);
    list.add(BUILD, error("a package is missing", 1));
    list.add(BUILD, ErrorListEntry { severity: Severity::Warning, ..error("unused", 2) });
    list.add(BUILD, ErrorListEntry { severity: Severity::Message, ..error("a hint", 3) });
    list.begin_run(BUILD, 2);

    // Act
    list.finish_project(BUILD, &project("Core").path, EarlierEntries::KeepWarnings);

    // Assert
    assert_eq!(descriptions(&list.snapshot()), ["unused", "a hint"]);
}

/// An error that is still there is one entry while both runs' entries are listed, and stays when the earlier ones go.
#[test]
fn finish_project_when_the_same_error_came_again_should_keep_it_once() {
    // Arrange
    let mut list = ErrorList::new();
    list.begin_run(BUILD, 1);
    list.add(BUILD, error("missing", 3));
    list.begin_run(BUILD, 2);
    list.add(BUILD, error("missing", 3));
    let while_running = list.snapshot();

    // Act
    list.finish_project(BUILD, &project("Core").path, EarlierEntries::Remove);

    // Assert
    assert_eq!(descriptions(&while_running), ["missing"]);
    assert_eq!(descriptions(&list.snapshot()), ["missing"]);
}

/// Covers ERRORLIST-050: each source replaces only its own entries.
#[test]
fn begin_run_when_another_source_has_entries_should_leave_them_alone() {
    // Arrange
    let mut list = ErrorList::new();
    list.add(OTHER, homeless("other, no project"));
    list.add(OTHER, error("other", 1));
    list.begin_run(BUILD, 1);
    list.add(BUILD, homeless("build, no project"));
    list.add(BUILD, error("build", 1));

    // Act
    list.begin_run(BUILD, 2);
    list.finish_project(BUILD, &project("Core").path, EarlierEntries::Remove);

    // Assert
    let snapshot = list.snapshot();
    assert_eq!(descriptions(&snapshot), ["other, no project", "other"]);
    assert!(snapshot.entries().iter().all(|shown| shown.source == OTHER));
}

/// Covers ERRORLIST-061: an id stays with its entry while others come and go, and is never given again.
#[test]
fn snapshot_when_entries_come_and_go_should_keep_each_ones_id() {
    // Arrange
    let mut list = ErrorList::new();
    list.begin_run(BUILD, 1);
    list.add(BUILD, error("stays", 10));
    let id_of =
        |snapshot: &ErrorListSnapshot, description: &str| snapshot.entries().iter().find(|shown| shown.entry.description == description).map(|shown| shown.id);
    let first = id_of(&list.snapshot(), "stays");
    list.add(BUILD, ErrorListEntry { project: None, ..error("goes", 1) });
    let gone = id_of(&list.snapshot(), "goes");
    list.begin_run(BUILD, 2);
    list.add(BUILD, error("comes", 1));

    // Act
    let snapshot = list.snapshot();

    // Assert
    assert_eq!(descriptions(&snapshot), ["comes", "stays"]);
    assert_eq!(id_of(&snapshot, "stays"), first);
    assert!(first.is_some() && gone.is_some() && first != gone);
    assert!(snapshot.entries().iter().all(|shown| Some(shown.id) != gone), "the id of a removed entry was given again");
}

/// Covers ERRORLIST-041: errors before warnings before messages, whatever came first, and the counts go on.
#[test]
fn add_when_the_limit_is_passed_should_keep_the_more_severe_and_count_all() {
    // Arrange
    let mut list = ErrorList::with_limit(100);
    let of = |severity: Severity, line: u32| ErrorListEntry { severity, ..error("text", line) };

    // Act
    (1..=80).for_each(|line| list.add(BUILD, of(Severity::Message, line)));
    (1..=80).for_each(|line| list.add(BUILD, of(Severity::Warning, line)));
    (1..=50).for_each(|line| list.add(BUILD, of(Severity::Error, line)));

    // Assert
    let snapshot = list.snapshot();
    let kept = |severity: Severity| snapshot.entries().iter().filter(|shown| shown.entry.severity == severity).count();
    assert_eq!((kept(Severity::Error), kept(Severity::Warning), kept(Severity::Message)), (50, 50, 0));
    assert_eq!((snapshot.count(Severity::Error), snapshot.count(Severity::Warning), snapshot.count(Severity::Message)), (50, 80, 80));
    assert_eq!(snapshot.left_out_count(), 110);
}

/// Covers ERRORLIST-033: the place follows its code through edits of its document. Entries start at line 5, column 5 (positions count from 0).
#[test]
fn map_through_edit_when_the_document_changes_should_move_the_place_with_its_code() {
    // Arrange
    let cases = [
        ("a line inserted above", at(0, 0)..at(0, 0), at(1, 0), (6, 5)),
        ("two lines removed above", at(1, 0)..at(3, 0), at(1, 0), (3, 5)),
        ("text inserted before it in its line", at(4, 0)..at(4, 0), at(4, 3), (5, 8)),
        ("its line split before it", at(4, 2)..at(4, 2), at(5, 0), (6, 3)),
        ("its line joined to the one above", at(3, 10)..at(4, 0), at(3, 10), (4, 15)),
        ("text inserted exactly there, which pushes the code on", at(4, 4)..at(4, 4), at(4, 6), (5, 7)),
        ("an edit behind it", at(4, 9)..at(4, 9), at(7, 0), (5, 5)),
        ("an edit below it", at(9, 0)..at(12, 0), at(9, 0), (5, 5)),
        ("its text deleted: where it was", at(3, 2)..at(6, 0), at(3, 2), (4, 3)),
    ];

    for (case, replaced, new_end, (line, column)) in cases {
        let mut list = ErrorList::new();
        list.add(BUILD, error("missing", 5));

        // Act
        list.map_through_edit(Path::new(FILE), replaced, new_end);

        // Assert
        assert_eq!(only_line(&list), Some(SourcePosition { line, column: Some(column) }), "case: {case}");
    }
}

#[test]
fn map_through_edit_when_another_file_changes_should_leave_the_place_alone() {
    // Arrange
    let mut list = ErrorList::new();
    list.add(BUILD, error("missing", 5));

    // Act
    list.map_through_edit(Path::new("/shop/Other.cs"), at(0, 0)..at(0, 0), at(3, 0));

    // Assert
    assert_eq!(only_line(&list).map(|position| position.line), Some(5));
}

/// Covers ERRORLIST-033: the build read the file before the edits that were made while it ran, so an entry that arrives after them is moved too.
#[test]
fn add_when_the_file_was_edited_since_the_run_began_should_map_the_place_through_those_edits() {
    // Arrange
    let mut list = ErrorList::new();
    list.map_through_edit(Path::new(FILE), at(0, 0)..at(0, 0), at(7, 0));
    list.begin_run(BUILD, 1);
    list.map_through_edit(Path::new(FILE), at(0, 0)..at(0, 0), at(1, 0));
    list.map_through_edit(Path::new(FILE), at(2, 0)..at(2, 0), at(3, 0));

    // Act
    list.add(BUILD, error("missing", 5));

    // Assert
    assert_eq!(only_line(&list).map(|position| position.line), Some(7));
}

/// Two entries that edits moved are told apart by where they were reported, so the same error of the next run replaces the moved one.
#[test]
fn finish_project_when_entries_were_moved_by_edits_should_still_replace_them() {
    // Arrange
    let mut list = ErrorList::new();
    list.begin_run(BUILD, 1);
    list.add(BUILD, error("missing", 5));
    list.map_through_edit(Path::new(FILE), at(0, 0)..at(0, 0), at(2, 0));
    list.begin_run(BUILD, 2);
    list.add(BUILD, error("missing", 7));

    // Act
    list.finish_project(BUILD, &project("Core").path, EarlierEntries::Remove);

    // Assert
    assert_eq!(only_line(&list).map(|position| position.line), Some(7));
}

/// Covers ERRORLIST-036.
#[test]
fn clear_when_there_are_entries_should_remove_them_and_the_run() {
    // Arrange
    let mut list = ErrorList::with_limit(1);
    list.begin_run(BUILD, 1);
    list.add(BUILD, error("one", 1));
    list.add(BUILD, error("two", 2));

    // Act
    list.clear();

    // Assert
    let snapshot = list.snapshot();
    assert!(snapshot.entries().is_empty());
    assert_eq!((snapshot.count(Severity::Error), snapshot.left_out_count(), snapshot.run_number()), (0, 0, None));
}
