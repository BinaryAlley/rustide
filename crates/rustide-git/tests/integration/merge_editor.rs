//! Integration tests for the tab of the merge editor: opening, taking sides, typing, undoing and moving about (specs/git/merge-editor.md).

use gpui::App;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_editor_view::{EditorView, register_text_editor};
use rustide_git::{
    ChangeKind, ChangeSection, CommittedVersion, ConflictKind, IndexStage, OngoingOperation, OngoingOperationKind, RepositorySnapshot,
    fixtures::RepositorySnapshotOverrides,
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, TextEdit, TextError};
use rustide_user_interface::{CommandDispatcher, DocumentView as _, StateRegistry, TextStep, UndoDirection, active_document};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, path_in_repository, run_as_agent, window_above_the_solution},
    changes_window::{ChangesWindow, in_conflict, modified, row_selector, snapshot_of},
    git_shell::{changed, work_path},
};

/// The common version.
pub(crate) const COMMON: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\n";

/// What Git calls ours: a conflict in the second line, and a change of its own in the fifth.
const OURS: &str = "one\nTWO ours\nthree\nfour\nFIVE ours\nsix\nseven\n";

/// What Git calls theirs: the other side of the conflict, and a change of its own in the last line.
const THEIRS: &str = "one\nTWO theirs\nthree\nfour\nfive\nsix\nSEVEN theirs\n";

/// The result before anything is decided.
const START: &str = "one\ntwo\nthree\nfour\nFIVE ours\nsix\nSEVEN theirs\n";

/// Returns the repository with `clash.txt` in conflict in the way `conflict` while an operation of `kind` is in progress.
fn snapshot_during(kind: OngoingOperationKind, conflict: ConflictKind) -> RepositorySnapshot {
    let operation = OngoingOperation { kind, step: None, current: "main".to_owned(), incoming: "topic".to_owned() };
    snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(operation)),
        files: Override::Fixed(vec![changed("clash.txt", ChangeSection::Unmerged, ChangeKind::InConflict(conflict))]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Opens the window with that repository, in which Git has `common` and the two sides.
///
/// # Errors
///
/// Returns why the window could not be opened.
pub(crate) fn window_with(kind: OngoingOperationKind, conflict: ConflictKind, common: Option<&str>) -> Result<ChangesWindow, String> {
    let changes = ChangesWindow::with_snapshot(&snapshot_during(kind, conflict))?;
    changes.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    for (stage, text) in [(IndexStage::Common, common), (IndexStage::Ours, Some(OURS)), (IndexStage::Theirs, Some(THEIRS))] {
        changes.git.shell.reader.answer_committed_file(stage.name(), "clash.txt", text);
    }
    Ok(changes)
}

/// Opens the merge editor of `clash.txt` in a merge.
///
/// # Errors
///
/// Returns why the window could not be opened.
pub(crate) fn merging() -> Result<ChangesWindow, String> {
    let mut changes = window_with(OngoingOperationKind::Merge, ConflictKind::BothModified, Some(COMMON))?;
    open(&mut changes);
    Ok(changes)
}

/// Runs `git.merge-file` for `clash.txt`.
pub(crate) fn open(changes: &mut ChangesWindow) -> CommandOutcome {
    run(changes, "git.merge-file", &[("path", &work_path("clash.txt").to_string_lossy())])
}

/// Runs the command `id` with `arguments` and lets everything go on that it began.
pub(crate) fn run(changes: &mut ChangesWindow, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let outcome = changes.run(id, arguments);
    changes.git.window.run_until_parked();
    outcome
}

/// Returns the state of the merge editor.
pub(crate) fn state(changes: &ChangesWindow) -> Value {
    changes.git.shell.context.read(|app| StateRegistry::read(app, "git.merge-editor")).unwrap_or_default()
}

/// Returns the text of the result.
#[expect(clippy::expect_used, reason = "Without the result there is nothing that the test could look at")]
pub(crate) fn result_text(changes: &ChangesWindow) -> String {
    changes.git.shell.context.read(|app| {
        let entry = active_document(app).expect("a tab is active");
        let editor = entry.main_view(app).downcast::<EditorView>().expect("the tab holds the result");
        editor.read(app).text_snapshot().map_or_default(|text| text.to_text())
    })
}

/// Types `text` into the result at `offset`.
///
/// # Errors
///
/// Returns why the editor refused it.
#[expect(clippy::expect_used, reason = "Without the result there is nothing that the test could type into")]
pub(crate) fn type_at(changes: &mut ChangesWindow, offset: usize, text: &str) -> Result<(), String> {
    let typed = changes.git.shell.context.update(|app| {
        let entry = active_document(app).expect("a tab is active");
        let editor = entry.main_view(app).downcast::<EditorView>().expect("the tab holds the result");
        editor.update(app, |view, context| {
            let version = view.model().map_or_default(rustide_editor::EditorModel::version);
            let edits = vec![TextEdit::new(ByteOffset::new(offset)..ByteOffset::new(offset), text.to_owned())];
            view.change_text(TextStep { name: "Typing".into(), version, edits }, context).map(drop)
        })
    });
    changes.git.window.run_until_parked();
    typed
}

/// Undoes or redoes one step of the active tab.
///
/// # Errors
///
/// Returns why it could not be done.
#[expect(clippy::expect_used, reason = "Without the tab there is nothing that the test could undo")]
pub(crate) fn take_step(changes: &mut ChangesWindow, direction: UndoDirection) -> Result<(), String> {
    let taken = changes.git.shell.context.update(|app| active_document(app).expect("a tab is active").take_steps(direction, 1, app));
    changes.git.window.run_until_parked();
    taken
}

/// Returns the sides that are taken of the block `number`, and whether it is open.
pub(crate) fn decided(changes: &ChangesWindow, number: usize) -> (Value, Value) {
    let told = state(changes);
    let block = told.get("blocks").and_then(|blocks| blocks.get(number.saturating_sub(1)));
    let part = |name: &str| block.and_then(|found| found.get(name)).cloned().unwrap_or_default();
    (part("taken"), part("isOpen"))
}

/// Covers MERGEEDITOR-001, MERGEEDITOR-013, MERGEEDITOR-051, MERGEEDITOR-052 and MERGEEDITOR-081: the tab opens with the differences merged that are no
/// conflict, says how many there are, and has unsaved changes from the start.
#[test]
fn merge_file_when_both_sides_changed_a_file_should_open_the_merged_text() {
    // Arrange
    let mut changes = window_with(OngoingOperationKind::Merge, ConflictKind::BothModified, Some(COMMON)).expect("the window opens");

    // Act
    let outcome = open(&mut changes);

    // Assert
    let told = state(&changes);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(result_text(&changes), START);
    assert_eq!((&told["incoming"], &told["current"]), (&json!("topic"), &json!("main")), "{told}");
    assert_eq!((&told["conflictCount"], &told["openCount"], &told["currentBlock"]), (&json!(1), &json!(1), &json!(1)), "{told}");
    assert_eq!(told["merged"], json!({ "incoming": 1, "current": 1, "both": 0 }));
    let kinds: Vec<&Value> = told["blocks"].as_array().map_or_default(|blocks| blocks.iter().map(|block| &block["kind"]).collect());
    assert_eq!(kinds, [&json!("conflict"), &json!("current"), &json!("incoming")]);
    let is_dirty = changes.git.shell.context.read(|app| active_document(app).is_some_and(|entry| entry.is_dirty(app)));
    assert!(is_dirty, "the merge is not accepted yet");
}

/// Covers MERGEEDITOR-001: a file that is open in the merge editor already keeps everything decided when it is opened again.
#[test]
fn merge_file_when_it_is_open_already_should_keep_what_was_decided() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    run(&mut changes, "git.merge-take-incoming", &[]);
    let before = result_text(&changes);

    // Act
    let outcome = open(&mut changes);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(result_text(&changes), before);
    assert_eq!(changes.git.shell.open_paths().len(), 1, "there is one tab");
}

/// Covers MERGEEDITOR-001: a double click on a file that both sides changed opens the merge editor.
#[test]
fn double_click_when_both_sides_changed_the_file_should_open_the_merge_editor() {
    // Arrange
    let mut changes = window_with(OngoingOperationKind::Merge, ConflictKind::BothModified, Some(COMMON)).expect("the window opens");
    let row = changes.index_of("unmerged", "clash.txt").expect("the row is there");

    // Act
    changes.double_click(row_selector("unmerged", row));
    changes.git.window.run_until_parked();

    // Assert
    assert_eq!(state(&changes)["conflictCount"], json!(1));
}

/// Covers MERGEEDITOR-002 and GITCONFLICT-023: in a rebase the user's own commits, which Git calls theirs, are Current.
#[test]
fn merge_file_when_a_rebase_is_in_progress_should_take_the_own_commits_as_current() {
    // Arrange
    let mut changes = window_with(OngoingOperationKind::Rebase, ConflictKind::BothModified, Some(COMMON)).expect("the window opens");
    open(&mut changes);

    // Act
    run(&mut changes, "git.merge-take-current", &[]);

    // Assert
    assert!(result_text(&changes).contains("TWO theirs"), "{}", result_text(&changes));
}

/// Covers MERGEEDITOR-003: when both sides added the file, every difference is a conflict, and the equal lines stand in the result.
#[test]
fn merge_file_when_both_sides_added_the_file_should_make_every_difference_a_conflict() {
    // Arrange
    let mut changes = window_with(OngoingOperationKind::Merge, ConflictKind::BothAdded, None).expect("the window opens");

    // Act
    open(&mut changes);

    // Assert
    let told = state(&changes);
    assert_eq!((&told["conflictCount"], &told["openCount"]), (&json!(3), &json!(3)), "{told}");
    assert_eq!(result_text(&changes), "one\nthree\nfour\nsix\n");
}

/// Covers MERGEEDITOR-004: a file that a side has deleted, and one that is not in conflict, are refused, and nothing opens.
#[test]
fn merge_file_when_there_is_nothing_to_merge_should_say_so_and_open_nothing() {
    for (conflict, path, said) in [
        (ConflictKind::DeletedByIncoming, "clash.txt", "deleted"),
        (ConflictKind::DeletedByCurrent, "clash.txt", "deleted"),
        (ConflictKind::BothModified, "other.txt", "not in conflict"),
    ] {
        // Arrange
        let mut changes = window_with(OngoingOperationKind::Merge, conflict, Some(COMMON)).expect("the window opens");

        // Act
        let outcome = run(&mut changes, "git.merge-file", &[("path", &work_path(path).to_string_lossy())]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(said)), "{conflict:?}, {path}: {outcome:?}");
        assert_eq!(state(&changes), Value::Null, "{conflict:?}, {path}");
    }
}

/// Covers MERGEEDITOR-031 to MERGEEDITOR-033: the first side takes the place of the common text, the second follows it, and without either the common text is
/// back while the conflict stays decided.
#[test]
fn merge_take_when_the_sides_are_ticked_and_unticked_should_fill_the_block() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    let steps = [
        ("git.merge-take-incoming", "TWO theirs\n", json!(["incoming"])),
        ("git.merge-take-current", "TWO theirs\nTWO ours\n", json!(["incoming", "current"])),
        ("git.merge-take-incoming", "TWO ours\n", json!(["current"])),
        ("git.merge-take-incoming", "TWO ours\nTWO theirs\n", json!(["current", "incoming"])),
        ("git.merge-take-current", "TWO theirs\n", json!(["incoming"])),
        ("git.merge-take-incoming", "two\n", json!([])),
    ];
    for (index, (command, lines, taken)) in steps.into_iter().enumerate() {
        // Act
        let outcome = run(&mut changes, command, &[("block", "1")]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "step {index}: {command}");
        assert_eq!(result_text(&changes), START.replacen("two\n", lines, 1), "step {index}: {command}");
        assert_eq!(decided(&changes, 1), (taken, json!(false)), "step {index}: {command}");
        assert_eq!(state(&changes)["openCount"], json!(0), "step {index}: {command}");
    }
}

/// Covers MERGEEDITOR-030, MERGEEDITOR-036 and MERGEEDITOR-080: a side without a box, a block that does not exist and what is no number are refused, and
/// nothing changes.
#[test]
fn merge_take_when_there_is_no_such_box_should_change_nothing() {
    for (command, block) in
        [("git.merge-take-incoming", "2"), ("git.merge-take-current", "3"), ("git.merge-take-current", "4"), ("git.merge-take-current", "0")]
    {
        // Arrange
        let mut changes = merging().expect("the window opens");

        // Act
        let outcome = run(&mut changes, command, &[("block", block)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} {block}: {outcome:?}");
        assert_eq!(result_text(&changes), START, "{command} {block}");
    }
}

/// Covers MERGEEDITOR-037: the box of a heading takes every conflict from its side in one step, and leaves all out when all are taken.
#[test]
fn merge_take_all_when_run_twice_should_take_and_leave_out_the_side() {
    // Arrange
    let mut changes = merging().expect("the window opens");

    // Act
    run(&mut changes, "git.merge-take-all-current", &[]);
    let after_first = (result_text(&changes), state(&changes)["takesAllCurrent"].clone());
    run(&mut changes, "git.merge-take-all-current", &[]);
    let after_second = (result_text(&changes), state(&changes)["takesAllCurrent"].clone());

    // Assert
    assert_eq!(after_first, (START.replacen("two\n", "TWO ours\n", 1), json!("all")));
    assert_eq!(after_second, (START.to_owned(), json!("none")));
}

/// Covers MERGEEDITOR-040 to MERGEEDITOR-044: typing in an open conflict decides it, a click replaces what was typed, and undoing takes both back one by one
/// with what was decided. The mark of unsaved changes stays.
#[test]
fn undo_when_typing_and_clicks_follow_each_other_should_take_back_one_at_a_time() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    let typed_text = START.replacen("two\n", "tXwo\n", 1);

    // Act
    let typed = type_at(&mut changes, "one\nt".len(), "X");
    let after_typing = (result_text(&changes), decided(&changes, 1));
    run(&mut changes, "git.merge-take-incoming", &[("block", "1")]);
    let after_click = (result_text(&changes), decided(&changes, 1));
    let first = take_step(&mut changes, UndoDirection::Undo);
    let after_first = (result_text(&changes), decided(&changes, 1));
    let second = take_step(&mut changes, UndoDirection::Undo);
    let after_second = (result_text(&changes), decided(&changes, 1));
    let third = take_step(&mut changes, UndoDirection::Redo);
    let after_third = (result_text(&changes), decided(&changes, 1));

    // Assert
    assert_eq!((typed, first, second, third), (Ok(()), Ok(()), Ok(()), Ok(())));
    assert_eq!(after_typing, (typed_text.clone(), (json!([]), json!(false))));
    assert_eq!(after_click, (START.replacen("two\n", "TWO theirs\n", 1), (json!(["incoming"]), json!(false))));
    assert_eq!(after_first, (typed_text.clone(), (json!([]), json!(false))));
    assert_eq!(after_second, (START.to_owned(), (json!([]), json!(true))));
    assert_eq!(after_third, (typed_text, (json!([]), json!(false))));
    let is_dirty = changes.git.shell.context.read(|app| active_document(app).is_some_and(|entry| entry.is_dirty(app)));
    assert!(is_dirty, "the merge is not accepted yet");
}

/// Covers MERGEEDITOR-050: going to the next and the previous block stops at the last and the first, and going to conflicts leaves out what was merged.
#[test]
fn merge_next_and_previous_when_run_should_go_from_block_to_block() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    let steps = [
        ("git.merge-next-conflict", 1),
        ("git.merge-next-difference", 2),
        ("git.merge-next-difference", 3),
        ("git.merge-next-difference", 3),
        ("git.merge-previous-difference", 2),
        ("git.merge-previous-conflict", 1),
        ("git.merge-previous-difference", 1),
    ];
    for (index, (command, expected)) in steps.into_iter().enumerate() {
        // Act
        run(&mut changes, command, &[]);

        // Assert
        assert_eq!(state(&changes)["currentBlock"], json!(expected), "step {index}: {command}");
    }
}

/// Covers MERGEEDITOR-012: the versions of the sides cannot be edited.
#[test]
fn typing_when_an_upper_text_has_the_focus_should_change_nothing() {
    for (command, text) in [("git.merge-focus-incoming", THEIRS), ("git.merge-focus-current", OURS)] {
        // Arrange
        let mut changes = merging().expect("the window opens");
        run(&mut changes, command, &[]);

        // Act
        let typed = type_at(&mut changes, 0, "X");

        // Assert
        assert!(typed.is_err(), "{command}");
        assert_eq!(result_text(&changes), text, "{command}: the part with the focus is the one that is held");
    }
}

/// Covers MERGEEDITOR-065: when the conflict ends elsewhere, accepting is off and what was decided can still be read. Load Again says that there is none.
#[test]
fn merge_editor_when_the_conflict_ends_elsewhere_should_say_so_and_keep_the_text() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    run(&mut changes, "git.merge-take-incoming", &[]);
    let before = result_text(&changes);

    // Act
    let answered = changes.read_again(vec![modified("clash.txt")]);
    changes.git.window.run_until_parked();
    let is_enabled = changes.git.shell.is_enabled("git.accept-merge");
    let outcome = run(&mut changes, "git.load-merge-again", &[]);

    // Assert
    assert_eq!(answered, Ok(()));
    assert_eq!(state(&changes)["bar"], json!("ended"));
    assert!(!is_enabled, "accepting is off");
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("not in conflict")), "{outcome:?}");
    assert_eq!(result_text(&changes), before);
}

/// Covers MERGEEDITOR-080 and AGENTS.md rule 30: what only changes the looks can be run in a merge editor.
#[test]
fn looks_when_a_merge_editor_is_active_should_be_enabled() {
    // Arrange
    let changes = merging().expect("the window opens");

    // Act
    let enabled =
        ["git.merge-show-conflicts-only", "git.merge-show-word-differences", "git.merge-vertical-view", "git.merge-horizontal-view", "git.merge-mixed-view"]
            .map(|id| changes.git.shell.is_enabled(id));

    // Assert
    assert_eq!(enabled, [true; 5]);
}

/// Covers MERGEEDITOR-004: a version that is no text of a size that can be compared is named in the tab, which then can be loaded again.
#[test]
fn merge_file_when_a_version_is_too_large_or_unreadable_should_say_which() {
    let versions = [
        (CommittedVersion::TooLarge { size: Some(1 << 40), date: None }, "current version of clash.txt is too large"),
        (
            CommittedVersion::NotText { reason: TextError::InvertedRange { start: ByteOffset::new(1), end: ByteOffset::new(0) }, size: 4, date: None },
            "current version of clash.txt is not text",
        ),
    ];
    for (version, said) in versions {
        // Arrange
        let mut changes = window_with(OngoingOperationKind::Merge, ConflictKind::BothModified, Some(COMMON)).expect("the window opens");
        changes.git.shell.reader.answer_committed_version(IndexStage::Ours.name(), "clash.txt", version);

        // Act
        open(&mut changes);

        // Assert
        let told = state(&changes);
        assert!(told["problem"].as_str().is_some_and(|problem| problem.contains(said)), "{said}: {told}");
        assert_eq!(told["blockCount"], json!(0), "{said}");
        assert!(changes.git.shell.is_enabled("git.load-merge-again") && !changes.git.shell.is_enabled("git.accept-merge"), "{said}");
    }
}

/// Covers MERGEEDITOR-005 and MCPOPTIONS-059: an agent closes no bar above a file outside of its folders.
#[test]
fn close_conflict_bar_when_an_agent_names_a_file_should_stay_in_its_folders() {
    for (path, is_inside) in [("Shop/clash.txt", true), ("Other/clash.txt", false)] {
        // Arrange
        let changes = window_above_the_solution(vec![in_conflict(path)]);

        // Act
        let named = path_in_repository(path);
        let outcome = run_as_agent(&changes.git.shell, None, &[], "git.close-conflict-bar", &[("path", &named)]);

        // Assert
        let expected = if is_inside { CommandOutcome::Completed } else { CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() } };
        assert_eq!(outcome, expected, "path: {path}");
    }
}

/// Covers MERGEEDITOR-082: an agent reads and changes nothing in the merge editor that a person has open for a file outside of its folders.
#[test]
fn merge_take_when_an_agent_works_outside_its_folders_should_change_nothing() {
    // Arrange
    let path = "Other/clash.txt";
    let mut changes = window_above_the_solution(vec![in_conflict(path)]);
    for (stage, text) in [(IndexStage::Common, COMMON), (IndexStage::Ours, OURS), (IndexStage::Theirs, THEIRS)] {
        changes.git.shell.reader.answer_committed_file(stage.name(), path, Some(text));
    }
    let opened = run(&mut changes, "git.merge-file", &[("path", &path_in_repository(path))]);

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], "git.merge-take-incoming", &[("block", "1")]);
    let read = |app: &mut App| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StateRegistry::read(agent_app, "git.merge-editor"));
    let told = changes.git.shell.context.update(read);

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(told, Some(json!({ "withheld": true })));
    assert_eq!(result_text(&changes), START);
}

/// Covers MERGEEDITOR-082: an agent opens the merge editor of a file in its folders without a permission, and of none outside.
#[test]
fn merge_file_when_an_agent_names_a_file_should_stay_in_its_folders() {
    for (path, is_open) in [("Shop/clash.txt", true), ("Other/clash.txt", false)] {
        // Arrange
        let changes = window_above_the_solution(vec![in_conflict(path)]);
        for (stage, text) in [(IndexStage::Common, COMMON), (IndexStage::Ours, OURS), (IndexStage::Theirs, THEIRS)] {
            changes.git.shell.reader.answer_committed_file(stage.name(), path, Some(text));
        }

        // Act
        let named = path_in_repository(path);
        let outcome = run_as_agent(&changes.git.shell, None, &[], "git.merge-file", &[("path", &named)]);

        // Assert
        let expected = if is_open { CommandOutcome::Completed } else { CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() } };
        assert_eq!(outcome, expected, "path: {path}");
        assert_eq!(state(&changes).is_null(), !is_open, "path: {path}");
        assert_eq!(changes.git.shell.reader.committed_file_reads().is_empty(), !is_open, "path: {path}");
    }
}
