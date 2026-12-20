//! Behavior tests for the sections of the Git Changes window and their trees (specs/git/git-changes.md, GITCHANGES-003 to GITCHANGES-012 and GITCHANGES-045 to
//! GITCHANGES-055), read as automation reads them.

use rustide_commands::CommandOutcome;
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, ConflictKind, RepositoryPath, RepositoryReading,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_theme::Theme;
use rustide_user_interface::{StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, DONE, entries, in_conflict, joined, modified, sample_files, sample_rows, snapshot_with, staged, tree},
    git_shell::{GitShell, changed, work_folder, work_path},
};

/// Covers GITCHANGES-045 to GITCHANGES-049 with the letters of files that are not staged: folders with nothing but one folder in them are one row with it,
/// folders come before files, and names are sorted without regard to case.
#[test]
fn rows_when_files_changed_should_be_a_tree_of_folders_and_files() {
    // Act
    let changes = ChangesWindow::with_files(sample_files()).expect("the window opens");

    // Assert
    assert_eq!(changes.outline("changes"), sample_rows());
    let expanded = ["samples/images", "src"].map(|folder| changes.row("changes", &joined(folder), "isExpanded"));
    assert_eq!(expanded, [const { Some(Value::Bool(true)) }; 2], "all folders start expanded");
    let kinds = [&*work_folder().to_string_lossy(), "src", "app.txt"].map(|name| changes.row("changes", name, "kind"));
    assert_eq!(kinds, ["repository", "folder", "file"].map(|kind| Some(json!(kind))));
}

/// Covers GITCHANGES-046 and GITCHANGES-047: folders are joined down to the first that holds more than one entry, or a file, and a name that only begins like
/// another one is another folder.
#[test]
fn rows_when_folders_are_nested_should_join_only_those_with_a_single_folder_in_them() {
    // Arrange
    let files = ["a/b/c/one.txt", "a/b/d/two.txt", "deep/er/est/file.txt", "x-ray/file.txt", "x/B.txt", "x/a.txt", "x/y/file.txt"].map(modified).to_vec();

    // Act
    let changes = ChangesWindow::with_files(files).expect("the window opens");

    // Assert
    let expected = [
        "  a/b",
        "    c",
        "      one.txt M",
        "    d",
        "      two.txt M",
        "  deep/er/est",
        "    file.txt M",
        "  x",
        "    y",
        "      file.txt M",
        "    a.txt M",
        "    B.txt M",
        "  x-ray",
        "    file.txt M",
    ];
    assert_eq!(changes.outline("changes").get(1..).unwrap_or_default(), expected.map(joined));
}

/// Covers GITCHANGES-046: whether a joined row is expanded belongs to the last folder in it, also when a change elsewhere divides the row or joins it again.
#[test]
fn rows_when_a_joined_folder_is_divided_should_keep_what_is_collapsed() {
    // Arrange
    let deep = || modified("a/b/c/one.txt");
    let mut changes = ChangesWindow::with_files(vec![deep(), modified("z.txt")]).expect("the window opens");
    changes.run_on("git.toggle-changes-node", "changes", "a/b/c");
    let joined_row = changes.outline("changes");

    // Act
    changes.read_again(vec![deep(), modified("a/two.txt"), modified("z.txt")]).expect("the repository is read");
    let divided = changes.outline("changes");
    changes.read_again(vec![deep(), modified("z.txt")]).expect("the repository is read");

    // Assert
    assert_eq!(joined_row.get(1..).unwrap_or_default(), ["  a/b/c", "  z.txt M"].map(joined));
    assert_eq!(
        divided.get(1..).unwrap_or_default(),
        ["  a", "    b/c", "    two.txt M", "  z.txt M"].map(joined),
        "the new row is expanded, the old one is not"
    );
    assert_eq!(changes.outline("changes"), joined_row);
}

/// Covers GITCHANGES-091: a row has the path that `git.changed-files` has for the same file, also when the name is not valid text, and a folder has its own.
#[test]
fn rows_when_files_have_the_same_name_should_tell_them_apart_by_their_paths() {
    // Arrange
    let files = vec![
        staged("a/same.txt"),
        modified("a/same.txt"),
        modified("b/c/same.txt"),
        changed(b"b/c/bad\xff.txt".as_slice(), ChangeSection::Changes, ChangeKind::Modified),
    ];

    // Act
    let changes = ChangesWindow::with_files(files).expect("the window opens");

    // Assert
    let of_rows = |section: &str, kind: &str| changes.paths(section, kind);
    assert_eq!(of_rows("changes", "file"), changes.changed_files("changes"));
    assert_eq!(of_rows("staged", "file"), changes.changed_files("staged"));
    assert_eq!(of_rows("changes", "folder"), ["a", "b/c"]);
}

/// Covers GITCHANGES-049, GITCHANGES-050, GITCHANGES-051, GITCONFLICT-011, GITBASE-090 and GITBASE-092: each kind of change with its letter and its tooltip,
/// which has all that a person can read about the file.
#[test]
fn rows_when_there_are_all_kinds_of_changes_should_say_what_happened() {
    // Arrange
    let with_old_path = |path: &str, kind: ChangeKind, old_path: &str| ChangedFile {
        old_path: Some(RepositoryPath::from_bytes(old_path.as_bytes().to_vec())),
        ..changed(path, ChangeSection::Staged, kind)
    };
    let files = vec![
        in_conflict("src/Clash.cs"),
        changed("src/Gone.cs", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::DeletedByIncoming)),
        with_old_path("src/New.cs", ChangeKind::Renamed, "src/Old.cs"),
        staged("src/Twice.cs"),
        modified("src/Twice.cs"),
        with_old_path("src/Copy.cs", ChangeKind::Copied, "src/Source.cs"),
        changed("src/Fresh.cs", ChangeSection::Changes, ChangeKind::Added),
        changed("src/Removed.cs", ChangeSection::Changes, ChangeKind::Deleted),
        changed(b"src/bad\xff.cs".as_slice(), ChangeSection::Changes, ChangeKind::Modified),
    ];
    let cases = [
        ("unmerged", "Clash.cs", "C", "conflict [both modified]"),
        ("unmerged", "Gone.cs", "C", "conflict [deleted by incoming]"),
        ("staged", "New.cs", "R", "renamed from "),
        ("staged", "Twice.cs", "M", "modified"),
        ("changes", "Twice.cs", "M", "modified"),
        ("staged", "Copy.cs", "A", "new"),
        ("changes", "Fresh.cs", "A", "new"),
        ("changes", "Removed.cs", "D", "deleted"),
        ("changes", "bad\u{fffd}.cs", "M", "modified"),
    ];

    // Act
    let changes = ChangesWindow::with_files(files).expect("the window opens");

    // Assert
    for (section, name, letter, word) in cases {
        assert_eq!(changes.row(section, name, "letter"), Some(json!(letter)), "case: {section} {name}");
        let tooltip = changes.row(section, name, "tooltip").unwrap_or_default().as_str().unwrap_or_default().to_owned();
        let lines: Vec<&str> = tooltip.lines().collect();
        let [first, second, third] = lines.as_slice() else { panic!("case: {section} {name}, not three lines: {tooltip}") };
        assert_eq!((*first, *second), (&*format!("Name: {name}"), &*format!("Folder: {}", work_path("src").display())), "case: {section} {name}");
        assert!(third.strip_prefix("Status: ").is_some_and(|status| status.starts_with(word)), "case: {section} {name}, tooltip: {tooltip}");
    }
    let folder_tooltip = changes.row("changes", "src", "tooltip");
    assert_eq!(folder_tooltip, Some(json!(work_path("src").to_string_lossy())), "a folder has its path");
    for (name, old_name) in [("New.cs", "Old.cs"), ("Copy.cs", "Source.cs")] {
        let tooltip = changes.row("staged", name, "tooltip").unwrap_or_default().to_string();
        assert!(tooltip.contains(old_name), "where {name} comes from is told: {tooltip}");
    }
    assert_eq!(changes.row("unmerged", "Clash.cs", "conflict"), Some(json!("both modified")));
}

/// Covers GITCHANGES-003, GITCHANGES-006, GITCHANGES-007, GITCHANGES-008 and GITCONFLICT-010: which sections there are, their order, their numbers and their
/// buttons. What is in a section decides whether it is there.
#[test]
fn sections_when_files_are_in_them_should_stand_in_their_order_with_their_numbers() {
    // Arrange
    let everything = vec![in_conflict("clash.txt"), staged("one.txt"), staged("two.txt"), modified("one.txt")];
    let cases = [
        (everything, vec!["related-items", "unmerged (1)", "staged (2)", "changes (1)", "stashes"]),
        (vec![modified("one.txt")], vec!["related-items", "changes (1)", "stashes"]),
        (vec![staged("one.txt")], vec!["related-items", "staged (1)", "changes", "stashes"]),
        (Vec::new(), vec!["related-items", "changes", "stashes"]),
    ];

    for (files, expected) in cases {
        // Act
        let changes = ChangesWindow::with_files(files).expect("the window opens");

        // Assert
        assert_eq!(changes.sections(), expected);
    }
}

/// Covers GITCHANGES-006, GITCHANGES-007, GITCHANGES-008, GITCHANGES-012, GITCONFLICT-010 and GITBASE-070: the words on the headers, what is expanded at
/// first, and the buttons with their tooltips. What comes in later stages is marked.
#[test]
fn sections_when_the_window_opens_should_have_their_names_and_buttons() {
    // Arrange
    let files = vec![in_conflict("clash.txt"), staged("one.txt"), modified("two.txt")];
    let cases = [
        ("related-items", "Related Items", false, vec![]),
        ("unmerged", "Unmerged Changes", true, vec!["Options"]),
        ("staged", "Staged Changes", true, vec!["Unstage All", "Options"]),
        ("changes", "Changes", true, vec!["Stage All", "Options"]),
        ("stashes", "Stashes", false, vec![]),
    ];

    // Act
    let changes = ChangesWindow::with_files(files).expect("the window opens");

    // Assert
    for (section, name, is_expanded, buttons) in cases {
        assert_eq!(changes.section(section, "name"), Some(json!(name)));
        assert_eq!(changes.section(section, "isExpanded"), Some(json!(is_expanded)), "case: {section}");
        assert_eq!(entries(changes.section(section, "buttons").as_ref()), buttons, "case: {section}");
    }
    let is_implemented = ["related-items", "stashes", "changes"].map(|section| changes.section(section, "isImplemented"));
    assert_eq!(is_implemented, [Some(json!(false)), Some(json!(false)), Some(json!(true))]);
}

/// Covers GITCHANGES-011 and GITCHANGES-012: what an empty section says, where not knowing is never shown as "no changes".
#[test]
fn sections_when_there_is_nothing_in_changes_should_say_why() {
    // Arrange
    let cases = [
        (Vec::new(), json!("Nothing has changed since the last commit.")),
        (vec![staged("one.txt")], json!("All changes are staged.")),
        (vec![modified("one.txt")], Value::Null),
    ];
    let shell = GitShell::new().expect("the service is created");
    let mut reading = ChangesWindow::new(shell).expect("the window opens");
    reading.git.shell.open_solution(&work_folder());

    // Act
    let while_reading = (reading.section("changes", "text"), reading.section("changes", "count"), reading.field("/commitButton/isEnabled"));
    let told: Vec<Option<Value>> = cases
        .iter()
        .map(|(files, _)| ChangesWindow::with_files(files.clone()).expect("the window opens"))
        .map(|changes| changes.section("changes", "text"))
        .collect();

    // Assert
    assert_eq!(while_reading, (Some(json!("Reading changes...")), Some(Value::Null), Some(json!(false))));
    for ((files, expected), text) in cases.iter().zip(told) {
        assert_eq!(text.as_ref(), Some(expected), "case: {files:?}");
    }
}

/// Covers GITCHANGES-006 and GITCHANGES-090: a section keeps its number while it is collapsed, and stays collapsed when the state is read again.
#[test]
fn toggle_changes_section_when_run_should_hide_and_show_its_rows() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![staged("one.txt"), modified("two.txt")]).expect("the window opens");
    let toggle = "git.toggle-changes-section";

    // Act
    changes.run(toggle, &[("section", "changes")]);
    let collapsed = (changes.outline("changes"), changes.outline("staged").len(), changes.sections());
    changes.read_again(vec![staged("one.txt"), modified("two.txt"), modified("three.txt")]).expect("the repository is read");
    let read_again = (changes.section("changes", "isExpanded"), changes.outline("changes"));
    changes.run(toggle, &[("section", "changes")]);
    let expanded = changes.outline("changes").len();
    let refused = [
        changes.run(toggle, &[("section", "related-items")]),
        changes.run(toggle, &[("section", "unmerged")]),
        changes.run(toggle, &[("section", "everything")]),
    ];

    // Assert
    assert_eq!(collapsed, (Vec::new(), 2, ["related-items", "staged (1)", "changes (1)", "stashes"].map(str::to_owned).to_vec()));
    assert_eq!(read_again, (Some(json!(false)), Vec::new()));
    assert_eq!(expanded, 3);
    for outcome in refused {
        assert!(!matches!(outcome, CommandOutcome::Completed | CommandOutcome::Unknown), "there is no such section to expand: {outcome:?}");
    }
}

/// Covers GITCHANGES-053, GITCHANGES-055, GITCHANGES-090 and GITBASE-015: a collapsed folder stays collapsed in its own section when the state is read again,
/// and the repository row collapses everything.
#[test]
fn toggle_changes_node_when_run_should_collapse_a_folder_in_its_section_only() {
    // Arrange
    let files = || vec![staged("src/a.txt"), modified("src/a.txt"), modified("src/b.txt"), modified("top.txt")];
    let mut changes = ChangesWindow::with_files(files()).expect("the window opens");
    let top = work_folder().display().to_string();

    // Act
    changes.run_on("git.toggle-changes-node", "changes", "src");
    let collapsed = (changes.outline("changes"), changes.row("changes", "src", "isExpanded"), changes.outline("staged").len());
    let more = files().into_iter().chain([modified("src/c.txt"), modified("other/d.txt")]).collect();
    changes.read_again(more).expect("the repository is read");
    let read_again = changes.outline("changes");
    changes.run_on("git.toggle-changes-node", "changes", "src");
    let expanded = changes.outline("changes").len();
    changes.run_on("git.toggle-changes-node", "changes", "");
    let without_anything = changes.outline("changes");
    let refused = [changes.run_on("git.toggle-changes-node", "changes", "top.txt"), changes.run_on("git.toggle-changes-node", "changes", "nowhere")];

    // Assert
    assert_eq!(collapsed, (vec![top.clone(), "  src".to_owned(), "  top.txt M".to_owned()], Some(json!(false)), 3));
    assert_eq!(read_again, [&*top, "  other", "    d.txt M", "  src", "  top.txt M"]);
    assert_eq!(expanded, 8);
    assert_eq!(without_anything, [top]);
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "there is nothing to collapse: {refused:?}");
}

/// Covers GITCHANGES-053 and GITCHANGES-090: each section has one selected row of its own, and selecting a row in a collapsed folder makes it visible.
#[test]
fn select_change_when_run_should_select_one_row_in_its_section() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![staged("src/a.txt"), modified("src/a.txt"), modified("src/b.txt")]).expect("the window opens");
    changes.run_on("git.toggle-changes-node", "changes", "src");

    // Act
    let outcomes = [changes.run_on("git.select-change", "changes", "src/b.txt"), changes.run_on("git.select-change", "staged", "src/a.txt")];
    let selected = ["changes", "staged"].map(|section| changes.selected(section));
    changes.run_on("git.select-change", "changes", "src/a.txt");
    let moved = ["changes", "staged"].map(|section| changes.selected(section));
    let refused = [changes.run_on("git.select-change", "staged", "src/b.txt"), changes.run_on("git.select-change", "everything", "src/b.txt")];

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(selected, [["b.txt"], ["a.txt"]]);
    assert_eq!(moved, [["a.txt"], ["a.txt"]]);
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "there is no such row: {refused:?}");
    assert_eq!(["changes", "staged"].map(|section| changes.selected(section)), moved, "a refused command changes nothing");
}

/// Covers GITCHANGES-055, GITCHANGES-060 and GITCHANGES-061: without a path the commands act on the selected row of their section, and the selection goes on to
/// the next row, so that one file after the other can be staged.
#[test]
fn stage_when_run_again_and_again_should_go_on_with_the_next_row() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    changes.run_on("git.select-change", "changes", "src/Basket.cs");
    let steps = [("src/Basket.cs", "Cart.cs"), ("src/Cart.cs", "app.txt"), ("app.txt", "Readme.md")];
    let mut files = sample_files();

    for (path, next) in steps {
        // Act
        let outcome = changes.run("git.stage", &[]);
        for file in files.iter_mut().filter(|file| file.path.to_text() == path) {
            file.section = ChangeSection::Staged;
        }
        let ended = changes.git.shell.end_next_operation(DONE, &snapshot_with(files.clone()));

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {path}, outcome: {outcome:?}");
        assert_eq!(ended, Ok(()), "case: {path}");
        assert_eq!(changes.selected("changes"), [next], "after {path}");
    }
    assert_eq!(changes.sections(), ["related-items", "staged (3)", "changes (2)", "stashes"]);
}

/// Covers GITCHANGES-055 and GITBASE-015: the selection stays on its file when others come and go, whatever row it is then.
#[test]
fn rows_when_the_state_is_read_again_should_keep_the_selection_on_its_file() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("b.txt"), modified("d.txt")]).expect("the window opens");
    changes.run_on("git.select-change", "changes", "d.txt");
    changes.git.shell.refresh();
    let while_reading = (changes.selected("changes"), changes.outline("changes").len());

    // Act
    let files = ["a.txt", "c.txt", "d.txt", "e.txt"].map(modified).to_vec();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_with(files)))).expect("the repository is read");

    // Assert
    assert_eq!(while_reading, (vec!["d.txt".to_owned()], 3), "the old state stays while the new one is read");
    assert_eq!(changes.selected("changes"), ["d.txt"]);
}

/// Covers GITCHANGES-055: after the last row the selection goes to the one before it, whoever took the file away, and an empty section has none.
#[test]
fn rows_when_the_selected_file_leaves_should_select_the_next_or_the_one_before() {
    let cases = [
        ("the next one", "b.txt", vec!["a.txt", "c.txt"], vec!["c.txt"]),
        ("the one before", "c.txt", vec!["a.txt", "b.txt"], vec!["b.txt"]),
        ("the next one that is left", "a.txt", vec!["c.txt"], vec!["c.txt"]),
        ("none", "b.txt", vec![], vec![]),
    ];

    for (case, selected, left, expected) in cases {
        // Arrange
        let mut changes = ChangesWindow::with_files(["a.txt", "b.txt", "c.txt"].map(modified).to_vec()).expect("the window opens");
        changes.run_on("git.select-change", "changes", selected);

        // Act
        changes.read_again(left.into_iter().map(modified).collect()).expect("the repository is read");

        // Assert
        assert_eq!(changes.selected("changes"), expected, "case: {case}");
    }
}

/// Covers GITCHANGES-055 and GITCHANGES-090: collapsing a folder around the selected row selects the folder, and collapsing another one selects nothing else.
#[test]
fn toggle_changes_node_when_the_selected_row_is_in_the_folder_should_select_the_folder() {
    // Arrange
    let files = vec![staged("src/a.txt"), modified("other/c.txt"), modified("src/deep/b.txt"), modified("src/d.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let top = work_folder().display().to_string();
    changes.run_on("git.select-change", "changes", "src/deep/b.txt");
    changes.run_on("git.select-change", "staged", "src/a.txt");

    // Act
    let steps = ["other", "src/deep", "src", "src", ""].map(|folder| {
        changes.run_on("git.toggle-changes-node", "changes", folder);
        changes.selected("changes")
    });

    // Assert
    assert_eq!(steps, [["b.txt"], ["deep"], ["src"], ["src"], [&*top]].map(|names| names.map(str::to_owned).to_vec()));
    assert_eq!(changes.selected("staged"), ["a.txt"], "the other section has its own selection");
}

/// Covers GITCHANGES-084, GITCHANGES-055 and GITCHANGES-090: the two commands collapse and expand every folder of the section they are told.
#[test]
fn collapse_all_changes_when_run_should_collapse_the_folders_of_one_section() {
    // Arrange
    let files = vec![staged("src/a.txt"), modified("src/deep/b.txt"), modified("src/d.txt"), modified("tools/e.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    changes.run_on("git.select-change", "changes", "src/deep/b.txt");
    changes.run_on("git.select-change", "staged", "src/a.txt");
    let before = [changes.outline("staged"), changes.outline("changes")];

    // Act
    changes.run("git.collapse-all-changes", &[("section", "changes")]);
    let collapsed = [changes.outline("staged"), changes.outline("changes")];
    let selected = changes.selected("changes");
    changes.run("git.expand-all-changes", &[("section", "changes")]);
    let refused = changes.run("git.collapse-all-changes", &[("section", "everything")]);

    // Assert
    let [staged_rows, rows] = &collapsed;
    assert_eq!(staged_rows, &before[0], "the other section stays as it is");
    assert!(!rows.iter().any(|row| row.contains("deep") || row.contains(".txt")), "only the outermost folders are left: {rows:?}");
    assert_eq!(selected, ["src"], "the outermost folder around it is selected");
    assert_eq!([changes.outline("staged"), changes.outline("changes")], before);
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "there is no such section: {refused:?}");
}

/// Covers GITCHANGES-054, GITCHANGES-090 and AGENTS.md rule 30: a changed file opens in the editor, and a deleted one cannot.
#[test]
fn open_changed_file_when_run_should_open_the_file_unless_it_is_deleted() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    changes.run_on("git.select-change", "changes", "app.txt");

    // Act
    let outcomes = [changes.run("git.open-changed-file", &[]), changes.run("git.open-changed-file", &[("path", &work_path("src/Cart.cs").to_string_lossy())])];
    let opened = changes.git.shell.open_paths();
    let deleted = changes.run("git.open-changed-file", &[("path", &work_path("src/Basket.cs").to_string_lossy())]);
    let elsewhere = changes.run("git.open-changed-file", &[("path", &work_path("unchanged.txt").to_string_lossy())]);

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(opened, [work_path("app.txt"), work_path("src/Cart.cs")]);
    let CommandOutcome::Failed { message } = deleted else { panic!("a deleted file cannot be opened: {deleted:?}") };
    assert!(message.contains("Basket.cs") && message.contains("deleted"), "message: {message}");
    assert!(changes.bar_text().contains("Basket.cs") && changes.bar_text().contains("deleted"), "message bar: {}", changes.bar_text());
    assert!(matches!(elsewhere, CommandOutcome::Failed { .. }), "the file has not changed: {elsewhere:?}");
    assert_eq!(changes.git.shell.open_paths(), opened);
}

/// Covers GITCHANGES-091, LONGSTATE-012, LONGSTATE-013 and LONGSTATE-020: the rows of all sections are one list that is read in parts.
#[test]
fn state_when_there_are_many_rows_should_return_the_part_that_was_asked_for() {
    // Arrange
    let files = (0..1_500).map(|index| modified(&format!("{index:05}.txt"))).chain([staged("only.txt")]).collect();
    let changes = ChangesWindow::with_files(files).expect("the window opens");
    // The repository row and the file of Staged Changes come before the repository row and the files of Changes.
    let row_count = 2 + 1 + 1_500;

    // Act
    let parts = [(0, 3), (1_000, 2_000), (row_count - 1, 5), (row_count, 5), (5, 0)].map(|(start, count)| changes.part(start, count));

    // Assert
    let is_long = changes.git.shell.context.read(|app| StateRegistry::is_long(app, "git.changes"));
    let length = |part: &Value| part.get("rows").and_then(Value::as_array).map(Vec::len);
    let name = |part: &Value, index: usize| part.pointer(&format!("/rows/{index}/name")).cloned();
    assert!(is_long);
    assert_eq!(parts.each_ref().map(length), [3, row_count - 1_000, 1, 0, 0].map(Some));
    assert!(parts.iter().all(|part| part.get("rowCount") == Some(&json!(row_count))));
    assert_eq!(parts.each_ref().map(|part| part.get("firstRow").cloned()), [0, 1_000, row_count - 1, row_count, 5].map(|row| Some(json!(row))));
    assert_eq!([name(&parts[0], 1), name(&parts[1], 0), name(&parts[2], 0)], ["only.txt", "00997.txt", "01499.txt"].map(|text| Some(json!(text))));
    assert_eq!(changes.part(0, 5_000).get("rows").and_then(Value::as_array).map(Vec::len), Some(StatePart::MAXIMUM_COUNT));
}

/// Covers GITBASE-010 and LONGSTATE-021: the window never shows another state than the rest of Rustide, however long its tree takes to build.
#[test]
fn state_when_a_large_one_arrives_should_change_together_with_the_repository() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("one.txt")]).expect("the window opens");
    changes.git.shell.refresh();
    let files = (0..10_000).map(|index| modified(&format!("folder{:02}/{index:05}.txt", index % 100))).collect();
    let read = changes.git.shell.next_read().expect("a read was started");
    let mut seen = Vec::new();

    // Act
    read.answer(RepositoryReading::Ready(Box::new(snapshot_with(files))));
    loop {
        let has_more = changes.git.shell.context.executor().tick();
        let in_repository = changes.git.shell.repository().pointer("/fileCounts/changes").cloned();
        let in_window = changes.section("changes", "count");
        assert_eq!(in_window, in_repository, "both say the same at every moment");
        if seen.last() != Some(&in_window) {
            seen.push(in_window);
        }
        if !has_more {
            break;
        }
    }

    // Assert
    assert_eq!(seen, [Some(json!(1)), Some(json!(10_000))]);
    assert_eq!(changes.field("/rowCount"), Some(json!(10_000 + 100 + 1)));
}

/// Covers GITBASE-015 and GITCHANGES-010: nothing of a repository is left when its solution is closed or another one is opened.
#[test]
fn state_when_the_solution_is_closed_should_show_nothing_of_its_repository() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    changes.run_on("git.toggle-changes-node", "changes", "src");
    changes.run("git.toggle-changes-section", &[("section", "changes")]);

    // Act
    changes.git.shell.close_solution();
    let closed = (changes.field("/rowCount"), changes.sections());
    changes.git.shell.open_solution(&work_folder());
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(sample_files()),
        ..RepositorySnapshotOverrides::default()
    });
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the repository is read");

    // Assert
    assert_eq!(closed, (Some(json!(0)), Vec::new()));
    assert_eq!(changes.outline("changes"), sample_rows(), "what was collapsed is remembered only while the solution is open");
}

/// Covers GITCHANGES-012 and GITCHANGES-006: without changes the Changes section has no number, no Stage All button and no tree.
#[test]
fn sections_when_changes_is_empty_should_have_no_number_and_no_stage_all_button() {
    // Arrange
    let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");

    // Act
    let buttons = entries(changes.section("changes", "buttons").as_ref());
    let count = changes.section("changes", "count");

    // Assert
    assert_eq!(buttons, ["Options"]);
    assert_eq!(count, Some(Value::Null));
    assert!(!changes.is_drawn(tree("changes")), "there is no tree of changes");
}

/// Covers GITCHANGES-051 and the edge case of a file name with a line break: the tooltip still has its three lines.
#[test]
fn rows_when_a_name_holds_a_line_break_should_keep_the_three_lines_of_the_tooltip() {
    // Arrange
    let changes = ChangesWindow::with_files(vec![modified("one\ntwo.txt")]).expect("the window opens");

    // Act
    let state = changes.part(0, StatePart::MAXIMUM_COUNT);
    let tooltip = state
        .get("rows")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("kind") == Some(&json!("file"))))
        .and_then(|row| row.get("tooltip"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();

    // Assert
    assert_eq!(tooltip.lines().count(), 3, "tooltip: {tooltip:?}");
}

/// Covers GITCHANGES-090: without a usable repository, toggling a section is refused as the other commands of the window are.
#[test]
fn toggle_changes_section_when_there_is_no_repository_should_refuse() {
    // Arrange
    let mut changes = ChangesWindow::new(GitShell::new().expect("the service is created")).expect("the window opens");

    // Act
    let outcome = changes.run("git.toggle-changes-section", &[("section", "changes")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "there is no section to toggle: {outcome:?}");
}

/// Covers GITCHANGES-051 and the edge case of a name with characters that cannot be shown: a renamed file whose old name holds a line break keeps the three
/// lines of its tooltip, with a replacement character where the line break was.
#[test]
fn rows_when_a_renamed_file_old_name_holds_a_line_break_should_keep_the_three_lines_of_the_tooltip() {
    // Arrange
    let renamed = ChangedFile {
        old_path: Some(RepositoryPath::from_bytes(b"src/old\nname.txt".to_vec())),
        ..changed("src/new.txt", ChangeSection::Staged, ChangeKind::Renamed)
    };
    let changes = ChangesWindow::with_files(vec![renamed]).expect("the window opens");

    // Act
    let tooltip = changes.row("staged", "new.txt", "tooltip").and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default();

    // Assert
    assert_eq!(tooltip.lines().count(), 3, "tooltip: {tooltip:?}");
    assert!(tooltip.contains("old\u{FFFD}name.txt"), "the line break is a replacement character: {tooltip:?}");
}

/// Covers GITCHANGES-080, NOTDONE-002 and NOTDONE-005: the "..." button of a section is marked as not implemented exactly while no row of its menu
/// works; the rows of the view, the filter and the comparison work from stage 2 on except the comparison, so the button is no longer red.
#[test]
fn section_options_when_a_row_of_its_menu_is_implemented_should_no_longer_be_marked() {
    // Arrange
    let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");
    changes.show();
    let wash = Theme::dark().colors.not_implemented_icon_wash;
    let button = changes.bounds("git-section-changes-menu-button");
    let is_marked = |shown: &mut ChangesWindow| shown.git.boxes_painted(wash).iter().any(|mark| mark.intersects(&button));

    // Act
    let buttons = changes.section("changes", "buttons").unwrap_or_default();
    let options = buttons
        .as_array()
        .and_then(|all| all.iter().find(|button| button.get("command") == Some(&json!("git.section-options"))))
        .cloned()
        .unwrap_or_default();
    let rows = options.pointer("/dropDown/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let works = |id: &str| rows.iter().any(|row| row.get("command") == Some(&json!(id)) && row.get("isImplemented") == Some(&json!(true)));
    let state = (options.get("isImplemented").cloned(), is_marked(&mut changes));

    // Assert
    assert!(works("git.toggle-changes-list-view") && works("git.toggle-changes-filter"), "rows of the menu work: {rows:?}");
    assert!(!works("git.toggle-open-as-default-action"), "the row that compares files is red until L1: {rows:?}");
    assert_eq!(state, (Some(json!(true)), false), "rows work, so the button is no longer red");
}
