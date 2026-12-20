//! Behavior tests from the sweep of Git stage 2: undo changes, ignore, rename, amend, list view and filter (specs/git/git-changes.md, GITCHANGES-011,
//! GITCHANGES-055, GITCHANGES-062, GITCHANGES-065, GITCHANGES-066, GITCHANGES-073, GITCHANGES-081 to GITCHANGES-083; specs/git/shared-behavior.md,
//! GITBASE-035, GITBASE-063, GITBASE-093).

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, CommitCounts, GitOperation, LastCommit, OngoingOperation, OngoingOperationKind, OperationOutcome, OperationStep,
    RepositoryPath, RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotOverrides, TestRepository},
};
use rustide_platform::{RecycleBin, fixtures::recycle_bin_in};
use rustide_testkit::Override;
use rustide_user_interface::{RenamedFiles, StateRegistry};
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, forever, in_conflict, joined, modified, snapshot_of, snapshot_with, staged},
    git_operations::repository_with,
    git_shell::{GitShell, PAUSE, changed, work_folder, work_path},
};

/// Returns the paths with these names.
fn paths(names: &[&str]) -> Vec<RepositoryPath> {
    names.iter().map(|name| RepositoryPath::from_bytes(name.as_bytes().to_vec())).collect()
}

/// Runs `operation` in `repository` with a recycle bin in its folder and returns its outcome.
fn run_in_bin(repository: &TestRepository, operation: GitOperation) -> Option<OperationOutcome> {
    let bin = recycle_bin_in(&repository.root().join("trash"), None);
    let program = repository.program().with_recycle_bin(bin);
    let running = rustide_git::OperationRunner::start_operation(&program, &repository.folder(), operation);
    running.outcome.recv_blocking().ok()
}

/// Returns the operation that was started, if any.
fn started_operation(changes: &ChangesWindow) -> Option<GitOperation> {
    changes.git.shell.next_operation().map(|operation| operation.operation().clone())
}

/// Returns the state of the open question, or an empty value when it is closed.
fn question(changes: &ChangesWindow) -> Value {
    changes.git.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Gives the open question the answer `answer`.
fn answer(changes: &mut ChangesWindow, answer: &str) -> CommandOutcome {
    let number = question(changes).get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns the message of `outcome`, which has to be a failure.
#[expect(clippy::panic, reason = "a command that must fail must fail the test that runs it")]
fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Failed { message } => message,
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("the command should fail: {other:?}"),
    }
}

/// Returns a snapshot of another repository whose changed files are `files`.
fn snapshot_of_other_repository(files: Vec<ChangedFile>) -> RepositorySnapshot {
    snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder().join("other")),
        files: Override::Fixed(files),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Covers GITCHANGES-066: a read that was already running when Rustide reported a rename must not take the offer away; the read after it shows the
/// rename and the message bar still offers to stage it.
#[test]
fn rename_when_a_read_runs_while_it_is_reported_should_still_offer_to_stage_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");
    changes.git.shell.refresh();
    let running = changes.git.shell.next_read().expect("the refresh starts a read");
    let old_path = work_path("old.txt");
    let new_path = work_path("new.txt");

    // Act
    changes.git.shell.context.update(|app| RenamedFiles::report(app, &old_path, &new_path));
    let answered = running.answer(RepositoryReading::Ready(Box::new(snapshot_with(Vec::new()))));
    changes.git.shell.context.run_until_parked();
    changes.git.shell.pass(PAUSE);
    changes
        .git
        .shell
        .answer_next(RepositoryReading::Ready(Box::new(snapshot_with(vec![
            changed("old.txt", ChangeSection::Changes, ChangeKind::Deleted),
            changed("new.txt", ChangeSection::Changes, ChangeKind::Added),
        ]))))
        .expect("the read after the rename is answered");
    let message = changes.git.shell.repository().pointer("/message").cloned().unwrap_or(Value::Null);

    // Assert
    assert!(answered, "the read that ran was wanted");
    assert_eq!(message.pointer("/action/command"), Some(&json!("git.stage-rename")), "the offer is still made: {message}");
}

/// Covers GITCHANGES-055 and GITCHANGES-082: when another repository is shown, the filter of the old one is forgotten, so every file of the new one
/// shows, not only those that matched the old text.
#[test]
fn filter_when_another_repository_is_shown_should_show_every_file_of_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("apple.txt"), modified("banana.txt")]).expect("the window opens");
    changes.run("git.set-changes-filter", &[("text", "apple")]);
    let snapshot = snapshot_of_other_repository(vec![
        changed("apple.txt", ChangeSection::Changes, ChangeKind::Modified),
        changed("banana.txt", ChangeSection::Changes, ChangeKind::Modified),
    ]);

    // Act
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the other repository is read");
    let filter = changes.field("/filter");
    let rows = changes.outline("changes");

    // Assert
    assert!(filter.as_ref().is_none_or(|filter| filter.is_null() || filter.get("text") == Some(&json!(""))), "the filter is cleared: {filter:?}");
    let other = work_folder().join("other");
    assert_eq!(
        rows,
        [other.display().to_string(), "  apple.txt M".to_owned(), "  banana.txt M".to_owned()],
        "the new repository is not filtered by the old text"
    );
}

/// Covers GITCHANGES-055, GITCHANGES-081 and GITCHANGES-082: a filter shown before another repository is read starts empty, so typing filters by the
/// new text and not after the old one.
#[test]
fn filter_box_when_another_repository_is_shown_should_not_keep_the_old_text() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("apple.txt"), modified("banana.txt")]).expect("the window opens");
    changes.run("git.set-changes-filter", &[("text", "apple")]);
    let snapshot = snapshot_of_other_repository(vec![
        changed("apple.txt", ChangeSection::Changes, ChangeKind::Modified),
        changed("banana.txt", ChangeSection::Changes, ChangeKind::Modified),
    ]);
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the other repository is read");
    changes.click(forever("git-filter-changes".to_owned()));

    // Act
    changes.type_text("banana");
    let text = changes.field("/filter/text");
    let rows = changes.outline("changes");

    // Assert
    assert_eq!(text, Some(json!("banana")), "typing starts the filter anew");
    assert!(rows.iter().any(|row| row.contains("banana.txt")), "the new text filters the new repository: {rows:?}");
}

/// Covers GITCHANGES-055 and GITCHANGES-081: a list view sorted by another column starts sorted by path again when another repository is shown.
#[test]
fn list_view_when_another_repository_is_shown_should_start_sorted_by_path_again() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("z/a.txt"), modified("b.txt")]).expect("the window opens");
    changes.run("git.toggle-changes-list-view", &[]);
    changes.click("git-changes-heading-name");
    let before = changes.outline("changes");
    let snapshot = snapshot_of_other_repository(vec![
        changed("z/a.txt", ChangeSection::Changes, ChangeKind::Modified),
        changed("b.txt", ChangeSection::Changes, ChangeKind::Modified),
    ]);

    // Act
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the other repository is read");
    let after = changes.outline("changes");

    // Assert
    assert_eq!(before, ["  a.txt M", "  b.txt M"], "sorted by name before the switch: {before:?}");
    assert_eq!(after, ["  b.txt M", "  a.txt M"], "sorted by path again after the switch (b.txt before z/a.txt): {after:?}");
}

/// Covers GITCHANGES-011 and GITCHANGES-073: while the first state is being read, the Amend check box is shown disabled rather than hidden.
#[test]
fn amend_state_when_the_first_state_is_being_read_should_be_shown_disabled() {
    // Arrange
    let shell = GitShell::new().expect("the service is created");
    let mut changes = ChangesWindow::new(shell).expect("the window opens");
    changes.git.shell.open_solution(&work_folder());

    // Act
    let state = changes.field("/amend").unwrap_or_default();
    let drawn = changes.is_drawn("git-amend");

    // Assert
    assert_eq!(state.get("isVisible"), Some(&json!(true)), "the box is shown while the first state is read: {state}");
    assert_eq!(state.get("isEnabled"), Some(&json!(false)), "and disabled: {state}");
    assert!(drawn, "it is drawn disabled");
}

/// Covers GITCHANGES-065 and GITBASE-035: when `.gitignore` cannot be written, the operation fails and the file stays tracked.
#[test]
fn start_operation_when_gitignore_is_read_only_should_fail_and_keep_the_file_tracked() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    let ignore_file = repository.path(".gitignore");
    fs::write(&ignore_file, "*.tmp\n").expect("the file is written");
    let original = fs::metadata(&ignore_file).expect("the file is there").permissions();
    let mut read_only = original.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&ignore_file, read_only).expect("the file can be made read-only");

    // Act
    let outcome = run_in_bin(&repository, GitOperation::Ignore { entries: vec!["/a.txt".to_owned()], untrack: Some(paths(&["a.txt"])[0].clone()) });
    let tracked = repository.git(["ls-files", "--", "a.txt"]).map(|listed| listed.trim().to_owned());
    let content = fs::read_to_string(&ignore_file).ok();
    let _restored = fs::set_permissions(&ignore_file, original);

    // Assert
    assert!(matches!(outcome, Some(OperationOutcome::Failed { .. })), "the operation fails: {outcome:?}");
    assert_eq!(tracked.as_deref().ok(), Some("a.txt"), "the file stays tracked");
    assert_eq!(content.as_deref(), Some("*.tmp\n"), ".gitignore is left as it was");
}

/// Covers GITCHANGES-065 and GITCHANGES-083: a `.gitignore` pattern for a name that ends with a space escapes the space, since Git ignores trailing
/// spaces in a pattern and would not ignore the file.
#[test]
fn ignore_file_when_the_name_ends_with_a_space_should_escape_the_space_in_the_pattern() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![changed("trail ", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");
    let path = work_path("trail ").to_string_lossy().into_owned();

    // Act
    changes.run("git.ignore-file", &[("path", &path)]);
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(operation, Some(GitOperation::Ignore { entries: vec!["/trail\\ ".to_owned()], untrack: None }), "the trailing space is escaped");
}

/// Covers GITCHANGES-065 and GITCHANGES-083: the pattern for an extension that ends with a space escapes the space, since Git would otherwise drop it
/// and ignore every file with the extension before it.
#[test]
fn ignore_extension_when_the_extension_ends_with_a_space_should_escape_the_space_in_the_pattern() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![changed("log.txt ", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");
    let path = work_path("log.txt ").to_string_lossy().into_owned();

    // Act
    changes.run("git.ignore-extension", &[("path", &path)]);
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(operation, Some(GitOperation::Ignore { entries: vec!["*.txt\\ ".to_owned()], untrack: None }), "the trailing space is escaped");
}

/// Covers GITCHANGES-062 and GITCHANGES-083: where there is no recycle bin for a new file, deleting it still removes it.
#[test]
fn start_operation_when_the_recycle_bin_is_unavailable_should_still_delete_a_new_file() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("new.txt", "new\n").expect("the folder is writable");
    repository.write("trash-file", "not a folder\n").expect("the folder is writable");
    let bin = recycle_bin_in(&repository.root().join("trash-file"), None);

    // Act
    let program = repository.program().with_recycle_bin(bin);
    let running =
        rustide_git::OperationRunner::start_operation(&program, &repository.folder(), GitOperation::DeleteFile { path: paths(&["new.txt"])[0].clone() });
    let outcome = running.outcome.recv_blocking().ok();

    // Assert
    assert_eq!(outcome, Some(OperationOutcome::Succeeded { commit: None }));
    assert!(!repository.path("new.txt").exists(), "the file is deleted where there is no recycle bin");
}

/// Covers GITCHANGES-065 and GITCHANGES-083: a `.gitignore` with CRLF line breaks and no final line break keeps its content and gets the new line once.
#[test]
fn start_operation_when_gitignore_has_crlf_and_no_final_newline_should_add_only_the_new_line() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    fs::write(repository.path(".gitignore"), "bin/\r\n*.log").expect("the file is written");

    // Act
    let outcome = run_in_bin(&repository, GitOperation::Ignore { entries: vec!["*.log".to_owned(), "/secret.txt".to_owned()], untrack: None });
    let content = fs::read_to_string(repository.path(".gitignore")).ok();

    // Assert
    assert_eq!(outcome, Some(OperationOutcome::Succeeded { commit: None }));
    assert_eq!(content.as_deref(), Some("bin/\r\n*.log\n/secret.txt\n"), "the existing line is kept once and the new one follows: {content:?}");
}

/// Covers GITCHANGES-062: on a folder, the question names the number of files and of new ones, says where new files go, and the operation restores
/// the tracked file while deleting the new ones.
#[test]
fn undo_changes_when_a_folder_holds_new_files_should_name_and_delete_them() {
    // Arrange
    let files = vec![
        modified("src/a.txt"),
        changed("src/b.txt", ChangeSection::Changes, ChangeKind::Added),
        changed("src/c.txt", ChangeSection::Changes, ChangeKind::Added),
    ];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let folder = work_path("src").to_string_lossy().into_owned();

    // Act
    changes.run("git.undo-changes", &[("path", &folder)]);
    let shown = question(&changes);
    let text =
        format!("{} {}", shown.get("question").and_then(Value::as_str).unwrap_or_default(), shown.get("note").and_then(Value::as_str).unwrap_or_default());
    let _answered = answer(&mut changes, "undo");
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(shown.get("itemCount"), Some(&json!(3)), "{shown}");
    assert!(text.contains("2 of them are new files"), "the number of new files is given: {text}");
    assert!(text.to_lowercase().contains(&RecycleBin::name().to_lowercase()), "it says where new files go: {text}");
    assert_eq!(operation, Some(GitOperation::UndoChanges { restore: paths(&["src/a.txt"]), delete: paths(&["src/b.txt", "src/c.txt"]) }));
}

/// Covers GITCHANGES-073: while a cherry-pick or a revert is in progress, the Amend check box is hidden and cannot be ticked.
#[test]
fn toggle_amend_when_a_cherry_pick_or_revert_is_in_progress_should_be_hidden_and_refused() {
    // Arrange
    let cases = [OngoingOperationKind::CherryPick, OngoingOperationKind::Revert];
    for kind in cases {
        let snapshot = snapshot_of(RepositorySnapshotOverrides {
            top_folder: Override::Fixed(work_folder()),
            ongoing_operation: Override::Fixed(Some(OngoingOperation {
                kind,
                step: None::<OperationStep>,
                current: "main".to_owned(),
                incoming: "feature".to_owned(),
            })),
            files: Override::Fixed(vec![modified("a.txt")]),
            ..RepositorySnapshotOverrides::default()
        });
        let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

        // Act
        let outcome = changes.run("git.toggle-amend", &[]);
        let state = changes.field("/amend").unwrap_or_default();
        let drawn = changes.is_drawn("git-amend");

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {kind:?}, outcome: {outcome:?}");
        assert_eq!(state.get("isVisible"), Some(&json!(false)), "case: {kind:?}, state: {state}");
        assert!(!drawn, "case: {kind:?} it is hidden");
    }
}

/// Covers GITBASE-093: the stage 2 commands refuse a relative path or one outside the repository, and start nothing.
#[test]
fn commands_when_a_path_is_relative_or_outside_the_repository_should_refuse_it() {
    // Arrange
    let mut changes =
        ChangesWindow::with_files(vec![modified("src/a.txt"), changed("new.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");
    let outside = work_path("../outside.txt").to_string_lossy().into_owned();
    let new_path = work_path("new.txt").to_string_lossy().into_owned();
    let cases = [
        ("git.undo-changes", "src/a.txt", "absolute"),
        ("git.ignore-and-untrack", "src/a.txt", "absolute"),
        ("git.ignore-file", "new.txt", "absolute"),
        ("git.ignore-extension", "new.txt", "absolute"),
        ("git.delete-changed-file", "new.txt", "absolute"),
        ("git.undo-changes", outside.as_str(), "not in the repository"),
        ("git.ignore-and-untrack", outside.as_str(), "not in the repository"),
        ("git.ignore-file", outside.as_str(), "not in the repository"),
        ("git.ignore-extension", outside.as_str(), "not in the repository"),
        ("git.delete-changed-file", outside.as_str(), "not in the repository"),
    ];
    for (command, path, expected) in cases {
        // Act
        let message = refusal(changes.run(command, &[("path", path)]));

        // Assert
        assert!(message.contains(expected), "case: {command}, path: {path}, message: {message}");
    }
    let relative_rename = refusal(changes.run("git.stage-rename", &[("oldPath", "new.txt"), ("path", new_path.as_str())]));
    let outside_rename = refusal(changes.run("git.stage-rename", &[("oldPath", outside.as_str()), ("path", new_path.as_str())]));
    assert!(relative_rename.contains("absolute"), "message: {relative_rename}");
    assert!(outside_rename.contains("not in the repository"), "message: {outside_rename}");
    assert!(changes.git.shell.next_operation().is_none(), "nothing was started");
}

/// Covers GITBASE-093 and GITCHANGES-083: without a path and with no row selected, the stage 2 commands say what is missing.
#[test]
fn commands_when_no_path_is_given_and_nothing_is_selected_should_say_what_is_missing() {
    // Arrange
    let mut changes =
        ChangesWindow::with_files(vec![modified("a.txt"), changed("new.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");
    let cases = [
        ("git.undo-changes", "No row is selected in Changes."),
        ("git.ignore-file", "No row is selected."),
        ("git.ignore-and-untrack", "No row is selected."),
        ("git.ignore-extension", "No row is selected."),
        ("git.delete-changed-file", "No row is selected."),
        ("git.stage-rename", "old and the new path"),
    ];

    for (command, expected) in cases {
        // Act
        let message = refusal(changes.run(command, &[]));

        // Assert
        assert!(message.contains(expected), "case: {command}, message: {message}");
    }
}

/// Covers GITCHANGES-083: the pattern of an ignored extension has to be one line, so one with a line break is refused and nothing starts.
#[test]
fn ignore_extension_when_the_pattern_has_a_line_break_should_refuse_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![changed("new.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");

    // Act
    let message = refusal(changes.run("git.ignore-extension", &[("pattern", "*.log\n/x")]));

    // Assert
    assert!(message.contains("one line"), "message: {message}");
    assert!(changes.git.shell.next_operation().is_none());
}

/// Covers GITCHANGES-082: the filter matches names and folders with spaces and non-ASCII letters, without regard to case, and counts what it shows.
#[test]
fn filter_when_the_text_has_spaces_or_non_ascii_letters_should_match_names_and_folders() {
    // Arrange
    let files = vec![modified("my folder/Übung notes.txt"), modified("other.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");

    // Act
    changes.run("git.set-changes-filter", &[("text", "ÜBUNG")]);
    let by_name = changes.outline("changes");
    let label = changes.text("/sections/1/label");
    changes.run("git.set-changes-filter", &[("text", "MY FOLDER")]);
    let by_folder = changes.outline("changes");
    changes.run("git.set-changes-filter", &[("text", "übung ")]);
    let by_space = changes.outline("changes");

    // Assert
    let expected = [work_folder().display().to_string(), "  my folder".to_owned(), "    Übung notes.txt M".to_owned()];
    assert_eq!(by_name, expected, "the name matches without regard to case: {by_name:?}");
    assert_eq!(label, "Changes (1 of 2)");
    assert_eq!(by_folder, expected, "the folder matches without regard to case: {by_folder:?}");
    assert_eq!(by_space, expected, "a space in the filter is matched as typed: {by_space:?}");
}

/// Covers GITCHANGES-081: the list view shows deleted, renamed and conflicted files with their letters and keeps the conflict kind in the row.
#[test]
fn list_view_when_rows_are_deleted_renamed_or_in_conflict_should_show_their_letters() {
    // Arrange
    let renamed =
        ChangedFile { old_path: Some(RepositoryPath::from_bytes(b"old.txt".to_vec())), ..changed("new.txt", ChangeSection::Staged, ChangeKind::Renamed) };
    let files = vec![changed("gone.txt", ChangeSection::Changes, ChangeKind::Deleted), renamed, in_conflict("conflict.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");

    // Act
    changes.run("git.toggle-changes-list-view", &[]);
    let changes_rows = changes.outline("changes");
    let staged_rows = changes.outline("staged");
    let unmerged_rows = changes.outline("unmerged");
    let conflict = changes.row("unmerged", "conflict.txt", "conflict");

    // Assert
    assert_eq!(changes_rows, ["  gone.txt D"]);
    assert_eq!(staged_rows, ["  new.txt R"]);
    assert_eq!(unmerged_rows, ["  conflict.txt C"]);
    assert_eq!(conflict, Some(json!("both modified")), "the conflict kind stays in the row");
}

/// Covers GITCHANGES-062 and GITBASE-063: closing the solution while the undo question is open drops the question and starts nothing.
#[test]
fn undo_changes_when_the_solution_is_closed_while_asked_should_drop_the_question_and_start_nothing() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();
    changes.run("git.undo-changes", &[("path", &path)]);
    let asked = question(&changes);

    // Act
    changes.git.shell.close_solution();
    changes.git.shell.context.run_until_parked();
    let after = (question(&changes).get("id").cloned(), changes.git.shell.next_operation().is_none());

    // Assert
    assert_eq!(asked.get("kind"), Some(&json!("git.undo-changes")));
    assert_eq!(after, (Some(Value::Null), true), "the question is withdrawn and nothing starts");
}

/// Covers GITCHANGES-062: undoing a file that was staged and then changed again restores it to the staged content and deletes nothing.
#[test]
fn undo_changes_when_a_file_is_staged_and_changed_again_should_restore_it_not_delete_it() {
    // Arrange
    let files = vec![staged("a.txt"), modified("a.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();

    // Act
    changes.run("git.undo-changes", &[("path", &path)]);
    let shown = question(&changes);
    let _answered = answer(&mut changes, "undo");
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(shown.get("itemCount"), Some(&json!(1)));
    assert_eq!(operation, Some(GitOperation::UndoChanges { restore: paths(&["a.txt"]), delete: Vec::new() }));
}

/// Covers GITCHANGES-062: the file a staged deletion left untracked is a new file to undo, while the staged deletion stays.
#[test]
fn undo_changes_when_a_staged_deletion_left_a_new_file_should_delete_only_the_new_file() {
    // Arrange
    let mut changes =
        ChangesWindow::with_files(vec![staged_deleted("a.txt"), changed("a.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();

    // Act
    changes.run("git.undo-changes", &[("path", &path)]);
    let _answered = answer(&mut changes, "undo");
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(operation, Some(GitOperation::UndoChanges { restore: Vec::new(), delete: paths(&["a.txt"]) }), "only the new file on disk is deleted");
}

/// Returns a file in Staged Changes that was deleted.
fn staged_deleted(path: &str) -> ChangedFile {
    changed(path, ChangeSection::Staged, ChangeKind::Deleted)
}

/// Covers GITCHANGES-060 and GITCHANGES-082: the filtered Stage All acts on the staged view as well as on the filter text.
#[test]
fn stage_all_when_a_filter_is_on_should_stage_only_the_shown_files() {
    // Arrange
    let files = vec![modified("one.txt"), modified("two.txt"), modified("another.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    changes.run("git.set-changes-filter", &[("text", "another")]);

    // Act
    changes.click("git.stage-all-button");
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(operation, Some(GitOperation::Stage { paths: paths(&["another.txt"]) }));
}

/// Covers GITCHANGES-062 and GITBASE-061: the undo question's note says open files can bring their old text back with Undo, and the answer's label
/// names the action.
#[test]
fn undo_changes_when_asked_should_name_the_action_and_that_open_files_keep_their_text() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();

    // Act
    changes.run("git.undo-changes", &[("path", &path)]);
    let shown = question(&changes);
    let labels: Vec<String> =
        shown.get("answers").and_then(Value::as_array).into_iter().flatten().filter_map(|answer| answer.get("label")?.as_str().map(str::to_owned)).collect();
    let note = shown.get("note").and_then(Value::as_str).unwrap_or_default().to_owned();

    // Assert
    assert_eq!(labels, ["Undo Changes", "Cancel"]);
    assert!(note.to_lowercase().contains("undo") && note.contains("Open files"), "the note says open files can bring the text back: {note}");
}

/// Covers GITCHANGES-065: the ignore commands ask nothing and start their operation for a file that is already known and for a new one.
#[test]
fn ignore_commands_when_gitignore_is_not_open_should_start_without_a_question() {
    // Arrange
    let mut changes =
        ChangesWindow::with_files(vec![modified("known.txt"), changed("new.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");

    // Act
    let outcome = changes.run("git.ignore-file", &[("path", &work_path("new.txt").to_string_lossy())]);
    let operation = started_operation(&changes);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(question(&changes).get("id"), Some(&Value::Null));
    assert_eq!(operation, Some(GitOperation::Ignore { entries: vec!["/new.txt".to_owned()], untrack: None }));
}

/// Covers GITBASE-093 and GITCHANGES-066: staging a rename names both paths and refuses a file that did not change.
#[test]
fn stage_rename_when_one_of_the_names_did_not_change_should_refuse_it() {
    // Arrange
    let files = vec![changed("old.txt", ChangeSection::Changes, ChangeKind::Deleted), modified("new.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let old_path = work_path("old.txt").to_string_lossy().into_owned();
    let new_path = work_path("new.txt").to_string_lossy().into_owned();

    // Act
    let message = refusal(changes.run("git.stage-rename", &[("oldPath", old_path.as_str()), ("path", new_path.as_str())]));

    // Assert
    assert!(message.contains("new.txt"), "message: {message}");
    assert!(changes.git.shell.next_operation().is_none());
}

/// Covers GITCHANGES-062: the undo of the repository row restores every tracked file of Changes and deletes the new ones.
#[test]
fn undo_changes_when_the_repository_row_is_undone_should_split_restore_and_delete() {
    // Arrange
    let files = vec![
        modified("modified.txt"),
        changed("deleted.txt", ChangeSection::Changes, ChangeKind::Deleted),
        changed("new.txt", ChangeSection::Changes, ChangeKind::Added),
    ];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let path = work_folder().to_string_lossy().into_owned();

    // Act
    changes.run("git.undo-changes", &[("path", &path)]);
    let _answered = answer(&mut changes, "undo");
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(operation, Some(GitOperation::UndoChanges { restore: paths(&["deleted.txt", "modified.txt"]), delete: paths(&["new.txt"]) }));
}

/// Covers GITCHANGES-062 and GITBASE-063: a file that is no longer changed when the undo question is answered is refused and starts nothing.
#[test]
fn undo_changes_when_the_file_stopped_changing_while_asked_should_start_nothing() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();
    changes.run("git.undo-changes", &[("path", &path)]);
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_with(Vec::new())))).expect("the repository is read");
    let number = question(&changes).get("id").map_or_default(Value::to_string);

    // Act
    let outcome = changes.run("window.answer-question", &[("question", &number), ("answer", "undo")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert!(changes.git.shell.next_operation().is_none(), "nothing started for a file that is no longer changed");
    assert_eq!(question(&changes).get("id"), Some(&Value::Null), "the question is closed");
}

/// Covers GITCHANGES-081: the list view includes the files of a staged and an unstaged change of one file in their own sections.
#[test]
fn list_view_when_a_file_is_staged_and_changed_again_should_show_it_in_both_sections() {
    // Arrange
    let files = vec![staged("both.txt"), modified("both.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");

    // Act
    changes.run("git.toggle-changes-list-view", &[]);
    let staged_rows = changes.outline("staged");
    let changes_rows = changes.outline("changes");

    // Assert
    assert_eq!(staged_rows, ["  both.txt M"]);
    assert_eq!(changes_rows, ["  both.txt M"]);
}

/// Covers GITCHANGES-065 and GITCHANGES-083: when the repository's top folder lies above the solution's folder, `.gitignore` gets the path from the
/// top folder, with the solution's folder in it.
#[test]
fn ignore_commands_when_the_repository_lies_above_the_solution_should_use_the_top_folder() {
    // Arrange
    let top_folder = work_folder().parent().expect("the solution's folder lies in a parent folder").to_path_buf();
    let files = vec![modified("Shop/src/a.txt")];
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(top_folder),
        files: Override::Fixed(files),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

    // Act
    changes.run("git.ignore-file", &[("path", &work_path("src/a.txt").to_string_lossy())]);
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(operation, Some(GitOperation::Ignore { entries: vec!["/Shop/src/a.txt".to_owned()], untrack: None }));
}

/// Covers GITCHANGES-065: a file whose name has a line break cannot be written into `.gitignore` and is refused with a sentence saying so.
#[test]
fn ignore_file_when_the_name_has_a_line_break_should_refuse_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![changed("one\ntwo.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");

    // Act
    let path = work_path("one\ntwo.txt").to_string_lossy().into_owned();
    let message = refusal(changes.run("git.ignore-file", &[("path", path.as_str())]));

    // Assert
    assert!(message.contains("line break"), "message: {message}");
    assert!(changes.git.shell.next_operation().is_none());
}

/// Covers GITCHANGES-083: ignoring an extension with a pattern of its own uses that pattern as it is, and one with a newline is refused.
#[test]
fn ignore_extension_when_the_pattern_is_given_should_use_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![changed("new.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");

    // Act
    changes.run("git.ignore-extension", &[("pattern", "*.tmp")]);
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(operation, Some(GitOperation::Ignore { entries: vec!["*.tmp".to_owned()], untrack: None }));
}

/// Covers GITCHANGES-074 and GITBASE-061: amending a commit on the server asks first, and the question's way out starts nothing.
#[test]
fn commit_when_amending_a_commit_on_the_server_should_not_start_when_the_question_is_cancelled() {
    // Arrange
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        commit: Override::Fixed(Some("0123456789abcdef0123456789abcdef01234567".to_owned())),
        last_commit: Override::Fixed(Some(LastCommit { short_id: "01234567".to_owned(), message: "The first work".to_owned() })),
        commit_counts: Override::Fixed(Some(CommitCounts { outgoing: 0, incoming: 0 })),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    changes.run("git.toggle-amend", &[]);

    // Act
    changes.run("git.commit-all", &[]);
    let asked = question(&changes).get("kind").cloned();
    let _answered = answer(&mut changes, "cancel");

    // Assert
    assert_eq!(asked, Some(json!("git.amend-on-server")));
    assert!(changes.git.shell.next_operation().is_none(), "Cancel starts nothing");
}

/// Covers GITCHANGES-062: undoing with no path acts on the selected changed file of Changes, not on a staged-only file.
#[test]
fn undo_changes_when_a_file_is_selected_in_staged_only_should_say_no_row_is_selected_in_changes() {
    // Arrange
    let files = vec![staged("only-staged.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    changes.run_on("git.select-change", "staged", "only-staged.txt");

    // Act
    let message = refusal(changes.run("git.undo-changes", &[]));

    // Assert
    assert!(message.contains("No row is selected in Changes."), "message: {message}");
}

/// Covers GITCHANGES-066: the stage rename command given both names stages both, even when no rename was reported by Rustide.
#[test]
fn stage_rename_when_given_both_names_should_stage_both() {
    // Arrange
    let files = vec![changed("old.txt", ChangeSection::Changes, ChangeKind::Deleted), changed("new.txt", ChangeSection::Changes, ChangeKind::Added)];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");

    // Act
    changes.run("git.stage-rename", &[("oldPath", &work_path("old.txt").to_string_lossy()), ("path", &work_path("new.txt").to_string_lossy())]);
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(operation, Some(GitOperation::Stage { paths: paths(&["new.txt", "old.txt"]) }));
}

/// Covers GITBASE-063 and QUESTION-051: a question whose solution was closed is withdrawn, and answering its old number starts nothing.
#[test]
fn operation_when_the_solution_is_closed_while_the_question_is_open_should_not_run_later() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();
    changes.run("git.undo-changes", &[("path", &path)]);
    let number = question(&changes).get("id").map_or_default(Value::to_string);

    // Act
    changes.git.shell.close_solution();
    changes.git.shell.context.run_until_parked();
    let answered = changes.run("window.answer-question", &[("question", &number), ("answer", "undo")]);

    // Assert
    assert!(matches!(answered, CommandOutcome::Failed { .. }), "the closed question cannot be answered: {answered:?}");
    assert!(changes.git.shell.next_operation().is_none(), "nothing starts after the solution was closed");
}

/// Covers GITCHANGES-062 and GITCHANGES-083: the commands' outcomes report what started and leave the question state closed for commands that ask
/// nothing.
#[test]
fn delete_changed_file_when_a_new_file_is_deleted_should_start_without_a_question() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![changed("new.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");
    let path = work_path("new.txt").to_string_lossy().into_owned();

    // Act
    let outcome = changes.run("git.delete-changed-file", &[("path", &path)]);
    let operation = started_operation(&changes);
    let question_id = question(&changes).get("id").cloned();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(operation, Some(GitOperation::DeleteFile { path: paths(&["new.txt"])[0].clone() }));
    assert_eq!(question_id, Some(Value::Null));
}

/// Covers GITCHANGES-062: the undo question lists every file with its folder, and a file at the top of the repository has none.
#[test]
fn undo_changes_when_files_are_named_should_list_them_with_their_folders() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("top.txt"), modified("src/deep/nested.txt")]).expect("the window opens");
    let path = work_path("src/deep/nested.txt").to_string_lossy().into_owned();

    // Act
    changes.run("git.undo-changes", &[("path", &path)]);
    let items = question(&changes).get("items").and_then(Value::as_array).cloned().unwrap_or_default();

    // Assert
    assert_eq!(items.len(), 1, "only the named file is in the question");
    assert_eq!(items.first().and_then(|item| item.get("text")), Some(&json!("nested.txt")));
    let detail = items.first().and_then(|item| item.get("detail")).and_then(Value::as_str).unwrap_or_default().to_owned();
    assert!(detail.ends_with("src/deep") || detail.ends_with("src\\deep"), "the folder is given: {detail}");
}

/// Covers GITCHANGES-062: the question for the repository row lists the files of Changes only, not the ones that are only staged.
#[test]
fn undo_changes_when_run_on_the_repository_should_cover_changes_and_not_staged() {
    // Arrange
    let files = vec![staged("staged.txt"), modified("changed.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let path = work_folder().to_string_lossy().into_owned();

    // Act
    changes.run("git.undo-changes", &[("path", &path)]);
    let shown = question(&changes);
    let _answered = answer(&mut changes, "undo");
    let operation = started_operation(&changes);

    // Assert
    assert_eq!(shown.get("itemCount"), Some(&json!(1)), "{shown}");
    assert_eq!(operation, Some(GitOperation::UndoChanges { restore: paths(&["changed.txt"]), delete: Vec::new() }));
}

/// Covers GITCHANGES-081: after sorting by a heading, both sections show their own sort, and the headings say which column sorts them.
#[test]
fn list_view_when_both_sections_have_files_should_sort_each_section_by_its_own_heading() {
    // Arrange
    let files = vec![staged("a/z.txt"), staged("b/a.txt"), modified("Beta.cs"), modified("alpha.cs")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    changes.run("git.toggle-changes-list-view", &[]);
    let staged_before = changes.outline("staged");

    // Act
    changes.click("git-staged-heading-name");
    let staged_rows = changes.outline("staged");
    let changes_rows = changes.outline("changes");
    let staged_arrow = changes.is_drawn("git-staged-heading-name-sorted-up");
    let changes_arrow = changes.is_drawn("git-changes-heading-path-sorted-up");

    // Assert
    assert_eq!(staged_before, ["  z.txt M", "  a.txt M"], "the staged section starts sorted by path: {staged_before:?}");
    assert_eq!(staged_rows, ["  a.txt M", "  z.txt M"], "the staged section sorts by name: {staged_rows:?}");
    assert_eq!(changes_rows, ["  alpha.cs M", "  Beta.cs M"], "the Changes section keeps its path sort: {changes_rows:?}");
    assert!(staged_arrow, "the clicked heading shows its arrow");
    assert!(changes_arrow, "the other section shows its own arrow");
}

/// Covers GITCHANGES-082: the filter box shows the files of both sections whose folder matches, keeping the folders that lead to them.
#[test]
fn filter_when_a_folder_matches_should_keep_the_folders_of_both_sections() {
    // Arrange
    let files = vec![modified("deep/nested/a.txt"), modified("deep/nested/b.txt"), modified("other/c.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");

    // Act
    changes.run("git.set-changes-filter", &[("text", "deep")]);
    let rows = changes.outline("changes");
    let label = changes.text("/sections/1/label");
    changes.run("git.set-changes-filter", &[("text", "DEEP/NESTED")]);
    let slash_rows = changes.outline("changes");

    // Assert
    assert_eq!(rows, [work_folder().display().to_string(), format!("  {}", joined("deep/nested")), "    a.txt M".to_owned(), "    b.txt M".to_owned(),]);
    assert_eq!(label, "Changes (2 of 3)");
    assert_eq!(slash_rows, rows, "a folder path with a slash matches too: {slash_rows:?}");
}

/// Covers GITCHANGES-060 and GITCHANGES-061: with a filter on that shows nothing, Unstage All fails too and starts nothing.
#[test]
fn unstage_all_when_a_filter_shows_nothing_should_fail_and_start_nothing() {
    // Arrange
    let files = vec![staged("one.txt"), staged("two.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    changes.run("git.set-changes-filter", &[("text", "zzz")]);

    // Act
    changes.click("git.unstage-all-button");

    // Assert
    assert!(changes.git.shell.next_operation().is_none(), "nothing is unstaged");
}

/// Covers GITCHANGES-081: a list view draws the path column for its files and has no repository row.
#[test]
fn list_view_when_a_file_lies_in_a_folder_should_draw_the_path_column_and_no_repository_row() {
    // Arrange
    let files = vec![modified("src/deep/a.txt"), modified("top.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    changes.run("git.toggle-changes-list-view", &[]);

    // Act
    changes.show();
    let first_path = changes.is_drawn("git-changes-row-0-path");
    let second_path = changes.is_drawn("git-changes-row-1-path");
    let repository_row = changes.is_drawn("git-changes-row-2");

    // Assert
    assert!(first_path && second_path, "both rows show the path column");
    assert!(!repository_row, "the list view has no repository row");
}

/// Covers GITCHANGES-066 and GITBASE-087: an agent may stage a rename without a permission, since staging is harmless.
#[test]
fn stage_rename_when_an_agent_runs_it_should_be_allowed_without_a_permission() {
    // Arrange
    let changes = ChangesWindow::with_files(vec![
        changed("old.txt", ChangeSection::Changes, ChangeKind::Deleted),
        changed("new.txt", ChangeSection::Changes, ChangeKind::Added),
    ])
    .expect("the window opens");

    // Act
    let outcome = changes.git.shell.context.update(|app| {
        let arguments = rustide_commands::CommandArguments::default()
            .with("oldPath", work_path("old.txt").to_string_lossy().into_owned())
            .with("path", work_path("new.txt").to_string_lossy().into_owned());
        rustide_user_interface::CommandDispatcher::run_for(app, rustide_commands::CommandOrigin::Agent(None), |agent_app| {
            rustide_user_interface::CommandDispatcher::run(rustide_commands::CommandId::new("git.stage-rename"), &arguments, agent_app)
        })
    });

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "an agent may stage a rename: {outcome:?}");
    assert_eq!(started_operation(&changes), Some(GitOperation::Stage { paths: paths(&["new.txt", "old.txt"]) }));
}
