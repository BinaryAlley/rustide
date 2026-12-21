//! Integration tests for stashes with the installed Git: making them, applying, popping and dropping them, the message bar, the questions, documents with
//! unsaved changes, the states and the files of a stash (specs/git/stashes.md, GITSTASH-010 to GITSTASH-031, GITBASE-050, GITBASE-051, GITBASE-060,
//! GITBASE-087, GITCONFLICT-031, GITHISTORY-091).

use std::fs;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{
    ASK_BEFORE_USING_UNSAVED_FILES, ChangeKind, ChangeSection, CommitFile, ConflictKind, GitOperation, RepositoryPath, RepositoryReader, RepositoryReading,
    Stash, StashKind,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StateRegistry};
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, modified, snapshot_of},
    git_shell::{GitShell, changed, work_folder, work_path},
    remote_operations::add_bare_remote,
};

/// Opens the window on `repository`, whose service reads and writes with the installed Git.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn window_with_repository(repository: &TestRepository) -> ChangesWindow {
    let program = repository.program();
    let mut shell = GitShell::with_program(&program).expect("the service is created");
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    let mut window = ChangesWindow::new(shell).expect("the window opens");
    window.git.shell.finish_reading();
    window
}

/// Returns the open question's state, or the closed one when there is none.
fn question(changes: &ChangesWindow) -> Value {
    changes.git.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Gives the open question the answer `answer`.
fn answer(changes: &mut ChangesWindow, answer: &str) -> CommandOutcome {
    let number = question(changes).get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns the labels of the answers of the open question, in order.
fn answer_labels(changes: &ChangesWindow) -> Vec<String> {
    question(changes)
        .get("answers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("label")?.as_str().map(str::to_owned))
        .collect()
}

/// Returns whether the answer `label` of the open question is the default and the way out.
fn is_safe_default(changes: &ChangesWindow, label: &str) -> bool {
    let answers = question(changes).get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let matching: Vec<&Value> = answers.iter().filter(|entry| entry.get("label") == Some(&json!(label))).collect();
    !matching.is_empty()
        && matching.iter().all(|entry| entry.get("isDefault") == Some(&json!(true)) && entry.get("isWayOut") == Some(&json!(true)))
        && answers.iter().filter(|entry| entry.get("isDefault") == Some(&json!(true))).count() == 1
}

/// Returns the stashes of `changes` as the state `git.stashes` lists them, newest first.
fn stashes_of(changes: &ChangesWindow) -> Vec<Value> {
    changes.git.state("git.stashes").get("stashes").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the text of the message bar.
fn bar_text(changes: &ChangesWindow) -> String {
    changes.git.shell.repository().pointer("/message/text").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Returns the id of the newest stash in `repository`, as Git lists it.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn newest_stash(repository: &TestRepository) -> String {
    repository.git(["stash", "list", "--format=%H"]).expect("git works").lines().next().unwrap_or_default().to_owned()
}

/// Returns the text of `name` in the repository, or `None` when there is no file.
fn read_file(repository: &TestRepository, name: &str) -> Option<String> {
    fs::read_to_string(repository.path(name)).ok()
}

/// Makes a repository with `names` committed and a change in `changed.txt`, where `changed.txt` is one of them.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn repository_with_changes(names: &[&str]) -> TestRepository {
    let repository = TestRepository::new().expect("git works");
    for name in names {
        repository.write(name, &format!("the text of {name}\n")).expect("the folder is writable");
    }
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "start"]).expect("git works");
    repository
}

/// Returns the staged paths of `repository`, as `git diff --cached --name-only` prints them.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn staged_paths(repository: &TestRepository) -> Vec<String> {
    repository.git(["diff", "--cached", "--name-only"]).expect("git works").lines().map(str::to_owned).collect()
}

/// Covers GITSTASH-010, GITSTASH-011 and GITSTASH-030: Stash All puts staged, unstaged and new files aside, takes the message box's text as the stash's
/// message, leaves the box empty, and says how many files it stashed.
#[test]
fn stash_all_when_changes_exist_should_set_aside_staged_unstaged_and_new_files_with_the_boxes_message() {
    // Arrange
    let repository = repository_with_changes(&["a.txt", "b.txt"]);
    repository.write("a.txt", "unstaged change\n").expect("the folder is writable");
    repository.write("b.txt", "staged change\n").expect("the folder is writable");
    repository.git(["add", "b.txt"]).expect("git works");
    repository.write("new.txt", "new file\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);
    changes.run("git.set-commit-message", &[("text", "cart rounding")]);

    // Act
    let outcome = changes.run("git.stash-all", &[]);
    changes.git.shell.finish_reading();
    let bar = bar_text(&changes);
    let message = changes.message();
    let stashes = stashes_of(&changes);
    let subject = repository.git(["stash", "list", "--format=%gs"]).expect("git works");
    let status = repository.git(["status", "--porcelain"]).expect("git works");

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("the text of a.txt\n"));
    assert_eq!(read_file(&repository, "b.txt").as_deref(), Some("the text of b.txt\n"));
    assert_eq!(read_file(&repository, "new.txt"), None, "the new file is gone from the folder");
    assert_eq!(status, "", "everything went into the stash");
    assert_eq!(bar, "Stashed 3 files.");
    assert_eq!(message, "", "the message is taken out of the box");
    assert_eq!(subject, "On main: cart rounding");
    assert_eq!(stashes.len(), 1);
    assert_eq!(stashes[0].get("message"), Some(&json!("cart rounding")));
    assert_eq!(stashes[0].get("branch"), Some(&json!("main")));
    assert_eq!(stashes[0].get("place"), Some(&json!("stash@{0}")));
    assert_eq!(stashes[0].get("fileCount"), Some(&json!(3)));
    assert!(stashes[0].get("date").and_then(Value::as_str).is_some_and(|date| !date.is_empty()), "{stashes:?}");
}

/// Covers GITSTASH-010: Stash All and Keep Staged leaves staged changes staged and new files that are not staged where they are, and puts the other changes
/// aside.
#[test]
fn stash_all_keep_staged_when_changes_are_staged_and_new_should_leave_them_in_place() {
    // Arrange
    let repository = repository_with_changes(&["a.txt", "b.txt"]);
    repository.write("a.txt", "staged change\n").expect("the folder is writable");
    repository.git(["add", "a.txt"]).expect("git works");
    repository.write("b.txt", "unstaged change\n").expect("the folder is writable");
    repository.write("new.txt", "new file\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    let outcome = changes.run("git.stash-all-keep-staged", &[]);
    changes.git.shell.finish_reading();
    let bar = bar_text(&changes);
    let staged = staged_paths(&repository);
    let status = repository.git(["status", "--porcelain"]).expect("git works");
    let stashes = stashes_of(&changes);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("staged change\n"), "staged content stays");
    assert_eq!(staged, vec!["a.txt".to_owned()], "and stays staged");
    assert_eq!(read_file(&repository, "b.txt").as_deref(), Some("the text of b.txt\n"), "the unstaged change is put aside");
    assert_eq!(read_file(&repository, "new.txt").as_deref(), Some("new file\n"), "the new file stays where it is");
    assert!(status.contains("?? new.txt"), "{status}");
    assert_eq!(stashes.len(), 1);
    assert_eq!(bar, "Stashed 2 files.");
    let subject = repository.git(["stash", "list", "--format=%gs"]).expect("git works");
    assert!(subject.starts_with("WIP on main:"), "Git's own description was used: {subject}");
}

/// Covers GITSTASH-011: without text in the message box, Git's own description becomes the stash's message.
#[test]
fn stash_all_when_the_message_box_is_empty_should_use_gits_description() {
    // Arrange
    let repository = repository_with_changes(&["a.txt"]);
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.stash-all", &[]);
    changes.git.shell.finish_reading();
    let stashes = stashes_of(&changes);

    // Assert
    assert_eq!(stashes.len(), 1);
    let message = stashes[0].get("message").and_then(Value::as_str).unwrap_or_default();
    assert!(message.starts_with("WIP on main:"), "Git's own description: {message}");
    assert_eq!(changes.message(), "");
}

/// Covers GITSTASH-012 and the edge case of a repository without a commit: the two commands are disabled while there is nothing to put aside, a file is
/// in conflict, or there is no commit yet.
#[test]
fn stash_all_when_there_is_nothing_to_stash_or_a_conflict_or_no_commit_should_be_disabled() {
    // Arrange: nothing to stash.
    let clean = repository_with_changes(&["a.txt"]);
    let mut clean_window = window_with_repository(&clean);
    let (clean_enabled, clean_outcome) = (clean_window.git.shell.is_enabled("git.stash-all"), clean_window.run("git.stash-all", &[]));
    // A repository without commits, with a new file.
    let empty = TestRepository::new().expect("git works");
    empty.write("new.txt", "new\n").expect("the folder is writable");
    let mut empty_window = window_with_repository(&empty);
    let (empty_enabled, empty_outcome) = (empty_window.git.shell.is_enabled("git.stash-all"), empty_window.run("git.stash-all", &[]));
    // A file in conflict.
    let conflicted = snapshot_of(RepositorySnapshotOverrides {
        commit: Override::Fixed(Some("16908a2237807f041f596c456f4598b23adef5a6".to_owned())),
        files: Override::Fixed(vec![changed("clash.txt", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified))]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut conflict_window = ChangesWindow::with_snapshot(&conflicted).expect("the window opens");

    // Act
    let conflict_enabled = conflict_window.git.shell.is_enabled("git.stash-all");
    let conflict_outcome = conflict_window.run("git.stash-all", &[]);
    let keep_staged_clean = clean_window.git.shell.is_enabled("git.stash-all-keep-staged");

    // Assert
    assert!(!clean_enabled, "nothing to stash");
    assert!(!matches!(clean_outcome, CommandOutcome::Started { .. }), "{clean_outcome:?}");
    assert!(!keep_staged_clean);
    assert!(!empty_enabled, "no commit yet");
    assert!(!matches!(empty_outcome, CommandOutcome::Started { .. }), "{empty_outcome:?}");
    assert!(!conflict_enabled, "a file is in conflict");
    assert!(!matches!(conflict_outcome, CommandOutcome::Started { .. }), "{conflict_outcome:?}");
}

/// Covers GITSTASH-021: Apply brings the changes back and keeps the stash, restoring what was staged as staged when asked and bringing everything back
/// unstaged otherwise.
#[test]
fn apply_stash_when_applied_should_keep_the_stash_and_restore_the_index_when_asked() {
    // Arrange
    let repository = repository_with_changes(&["a.txt", "b.txt"]);
    repository.write("a.txt", "stashed\n").expect("the folder is writable");
    repository.write("b.txt", "stashed staged\n").expect("the folder is writable");
    repository.git(["add", "a.txt", "b.txt"]).expect("git works");
    repository.git(["stash", "push", "--quiet", "--message", "mine"]).expect("git works");
    let stash = newest_stash(&repository);
    let mut changes = window_with_repository(&repository);

    // Act: all as unstaged.
    let applied = changes.run("git.apply-stash", &[("stash", &stash)]);
    changes.git.shell.finish_reading();
    let unstaged_staged = staged_paths(&repository);
    let unstaged_text = read_file(&repository, "a.txt");
    // Put the files back to the last commit, then apply with --index.
    repository.git(["checkout", "--quiet", "--", "."]).expect("git works");
    changes.git.shell.refresh();
    changes.git.shell.finish_reading();
    let applied_index = changes.run("git.apply-stash", &[("stash", &stash), ("index", "true")]);
    changes.git.shell.finish_reading();
    let staged = staged_paths(&repository);
    let stashes = stashes_of(&changes);

    // Assert
    assert!(matches!(applied, CommandOutcome::Started { .. }), "{applied:?}");
    assert!(matches!(applied_index, CommandOutcome::Started { .. }), "{applied_index:?}");
    assert_eq!(unstaged_staged, Vec::<String>::new(), "everything came back unstaged");
    assert_eq!(unstaged_text.as_deref(), Some("stashed\n"));
    assert_eq!(staged, vec!["a.txt".to_owned(), "b.txt".to_owned()], "what was staged comes back staged with --index");
    assert_eq!(stashes.len(), 1, "Apply keeps the stash");
    assert_eq!(stashes[0].get("id"), Some(&json!(stash)));
}

/// Covers GITSTASH-021 and GITSTASH-025: Pop brings the changes back and removes the stash, found by its commit.
#[test]
fn pop_stash_when_it_applies_cleanly_should_remove_the_stash() {
    // Arrange
    let repository = repository_with_changes(&["a.txt"]);
    repository.write("a.txt", "stashed\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "mine"]).expect("git works");
    let stash = newest_stash(&repository);
    let mut changes = window_with_repository(&repository);

    // Act
    let popped = changes.run("git.pop-stash", &[("stash", &stash)]);
    changes.git.shell.finish_reading();

    // Assert
    assert!(matches!(popped, CommandOutcome::Started { .. }), "{popped:?}");
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("stashed\n"));
    assert_eq!(stashes_of(&changes).len(), 0);
    assert_eq!(repository.git(["stash", "list"]).expect("git works"), "");
}

/// Covers GITSTASH-022, GITCONFLICT-031 and GITCONFLICT-002: a Pop that meets conflicts keeps the stash, shows the files in Unmerged Changes, says
/// "Conflicts to resolve" under the branch box and keeps the stash in the message bar.
#[test]
fn pop_stash_when_changes_conflict_should_keep_the_stash_and_show_unmerged_changes() {
    // Arrange
    let repository = repository_with_changes(&["a.txt"]);
    add_bare_remote(&repository, "origin").expect("git works");
    repository.write("a.txt", "stashed\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "mine"]).expect("git works");
    let stash = newest_stash(&repository);
    repository.write("a.txt", "other\n").expect("the folder is writable");
    repository.git(["commit", "--quiet", "--all", "--message", "other"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.pop-stash", &[("stash", &stash)]);
    changes.git.shell.finish_reading();
    let stashes = stashes_of(&changes);
    let conflicts = changes.git.state("git.changed-files").get("files").and_then(Value::as_array).cloned().unwrap_or_default();
    let line = (changes.text("/commitsLine/text"), changes.field("/commitsLine/hasWarning"), changes.text("/commitsLine/tooltip"));
    let bar = (changes.git.shell.repository().pointer("/message/kind").cloned(), bar_text(&changes));
    let toolbar = (0..4).map(|index| changes.field(&format!("/toolbar/{index}/isEnabled"))).collect::<Vec<_>>();
    let amend_visible = changes.field("/amend/isVisible");

    // Assert
    assert_eq!(stashes.len(), 1, "Pop keeps the stash when it conflicts");
    let has_unmerged = conflicts.iter().any(|file| file.get("section") == Some(&json!("unmerged")) && file.get("path") == Some(&json!("a.txt")));
    assert!(has_unmerged, "the file is in conflict: {conflicts:?}");
    assert!(changes.sections().contains(&"unmerged (1)".to_owned()), "{:?}", changes.sections());
    assert_eq!(line.0, "Conflicts to resolve");
    assert_eq!(line.1, Some(json!(true)), "a warning glyph leads the line");
    assert!(line.2.contains("Unmerged Changes"), "{line:?}");
    assert_eq!(bar.0, Some(json!("warning")));
    assert!(bar.1.contains("stash was kept") && bar.1.contains("Unmerged Changes"), "the bar says the stash was kept: {}", bar.1);
    assert!(toolbar.iter().all(|enabled| enabled == &Some(json!(true))), "Fetch, Pull, Push and Sync stay enabled (GITCONFLICT-031): {toolbar:?}");
    assert_eq!(amend_visible, Some(json!(true)), "Amend stays (GITCONFLICT-031)");
}

/// Covers GITSTASH-021 and GITCONFLICT-031: applying a stash that conflicts leaves the files in Unmerged Changes and keeps the stash, and the message bar
/// says that conflicts are there.
#[test]
fn apply_stash_when_changes_conflict_should_keep_the_stash_and_show_unmerged_changes() {
    // Arrange
    let repository = repository_with_changes(&["a.txt"]);
    repository.write("a.txt", "stashed\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "mine"]).expect("git works");
    let stash = newest_stash(&repository);
    repository.write("a.txt", "other\n").expect("the folder is writable");
    repository.git(["commit", "--quiet", "--all", "--message", "other"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.apply-stash", &[("stash", &stash)]);
    changes.git.shell.finish_reading();
    let bar = (changes.git.shell.repository().pointer("/message/kind").cloned(), bar_text(&changes));
    let line = changes.text("/commitsLine/text");
    let stashes = stashes_of(&changes);

    // Assert
    assert_eq!(stashes.len(), 1, "the stash stays");
    assert_eq!(line, "Conflicts to resolve");
    assert_eq!(bar.0, Some(json!("warning")));
    assert!(bar.1.contains("Unmerged Changes"), "{bar:?}");
    assert!(changes.sections().contains(&"unmerged (1)".to_owned()), "{:?}", changes.sections());
}

/// Covers GITSTASH-023: when files that would be written have uncommitted changes, Git refuses, and Rustide shows Git's message and the files.
#[test]
fn apply_stash_when_files_have_uncommitted_changes_should_fail_with_gits_message_and_the_files() {
    // Arrange
    let repository = repository_with_changes(&["a.txt"]);
    repository.write("a.txt", "stashed\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "mine"]).expect("git works");
    let stash = newest_stash(&repository);
    repository.write("a.txt", "local\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.apply-stash", &[("stash", &stash)]);
    changes.git.shell.finish_reading();
    let message = changes.git.shell.repository().get("message").cloned().unwrap_or_default();
    let text = bar_text(&changes);
    let details = message.get("details").and_then(Value::as_str).unwrap_or_default().to_owned();

    // Assert
    assert_eq!(message.get("kind"), Some(&json!("warning")));
    assert!(text.contains("Could not apply the stash"), "the bar says what did not work: {text}");
    assert!(text.contains("a.txt"), "the bar names the files Git named (GITSTASH-023): {text}");
    assert!(details.contains("would be overwritten"), "Git's message is in the details: {details}");
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("local\n"), "nothing changed on disk");
    assert_eq!(stashes_of(&changes).len(), 1);
}

/// Covers GITSTASH-024, GITBASE-060, GITBASE-061 and GITBASE-063: Drop asks first with Cancel as the default and the way out, names the stash, and
/// afterwards offers Undo in the message bar, which puts the stash back.
#[test]
fn drop_stash_when_confirmed_should_ask_first_and_offer_undo_that_restores_it() {
    // Arrange
    let repository = repository_with_changes(&["a.txt", "b.txt"]);
    repository.write("a.txt", "first\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "first stash"]).expect("git works");
    repository.write("b.txt", "second\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "second stash"]).expect("git works");
    let stash = newest_stash(&repository);
    let mut changes = window_with_repository(&repository);

    // Act
    let asked = changes.run("git.drop-stash", &[("stash", &stash)]);
    let shown = question(&changes);
    let labels = answer_labels(&changes);
    let default_is_cancel = is_safe_default(&changes, "Cancel");
    let canceled = answer(&mut changes, "cancel");
    let after_cancel = stashes_of(&changes).len();
    changes.run("git.drop-stash", &[("stash", &stash)]);
    let confirmed = answer(&mut changes, "drop");
    changes.git.shell.finish_reading();
    let after_drop = stashes_of(&changes);
    let bar = changes.git.shell.repository().get("message").cloned().unwrap_or_default();
    let undone = changes.run("git.restore-dropped-stash", &[]);
    changes.git.shell.finish_reading();
    let after_undo = stashes_of(&changes);

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(shown.get("kind"), Some(&json!("git.drop-stash")));
    assert_eq!(shown.get("title"), Some(&json!("Drop Stash")));
    let text = shown.get("question").and_then(Value::as_str).unwrap_or_default();
    let items = shown.get("items").map_or_default(Value::to_string);
    assert!(text.contains("second stash") || items.contains("second stash"), "the question names the stash: {shown}");
    assert_eq!(labels, ["Drop", "Cancel"]);
    assert!(default_is_cancel, "Cancel is the default and the way out");
    assert!(matches!(canceled, CommandOutcome::Completed), "{canceled:?}");
    assert_eq!(after_cancel, 2, "nothing was dropped after Cancel");
    assert!(matches!(confirmed, CommandOutcome::Completed), "{confirmed:?}");
    assert_eq!(after_drop.len(), 1, "one stash is gone");
    assert!(after_drop.iter().all(|entry| entry.get("id") != Some(&json!(stash))), "the named stash is gone");
    assert_eq!(bar.get("action").and_then(|action| action.get("label")), Some(&json!("Undo")));
    assert_eq!(bar.get("action").and_then(|action| action.get("command")), Some(&json!("git.restore-dropped-stash")));
    assert!(matches!(undone, CommandOutcome::Started { .. }), "{undone:?}");
    assert_eq!(after_undo.len(), 2, "Undo puts the stash back");
    assert!(after_undo.iter().any(|entry| entry.get("id") == Some(&json!(stash))));
}

/// Covers GITSTASH-024: the Undo in the message bar lasts until the next operation, after which the dropped stash cannot be restored any more.
#[test]
fn restore_dropped_stash_when_another_operation_started_should_fail() {
    // Arrange
    let repository = repository_with_changes(&["a.txt"]);
    repository.write("a.txt", "stashed\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "mine"]).expect("git works");
    let stash = newest_stash(&repository);
    let mut changes = window_with_repository(&repository);
    changes.run("git.drop-stash", &[("stash", &stash)]);
    answer(&mut changes, "drop");
    changes.git.shell.finish_reading();

    // Act: another operation starts, then the restore is asked for.
    repository.write("a.txt", "changed again\n").expect("the folder is writable");
    changes.git.shell.refresh();
    changes.git.shell.finish_reading();
    changes.run("git.stash-all", &[("message", "another")]);
    changes.git.shell.finish_reading();
    let restored = changes.run("git.restore-dropped-stash", &[]);
    let bar_action = changes.git.shell.repository().pointer("/message/action").cloned();

    // Assert
    assert!(matches!(restored, CommandOutcome::Failed { .. }), "the offer is gone: {restored:?}");
    assert_eq!(bar_action, None, "no Undo is offered for the newer operation");
    assert_eq!(stashes_of(&changes).len(), 1, "only the newer stash is there");
}

/// Covers GITSTASH-024 and GITBASE-061: Drop All asks with the number of stashes and lists all of them, and has no Undo afterwards.
#[test]
fn drop_all_stashes_when_confirmed_should_name_their_number_and_have_no_undo() {
    // Arrange
    let repository = repository_with_changes(&["a.txt", "b.txt"]);
    repository.write("a.txt", "first\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "first stash"]).expect("git works");
    repository.write("b.txt", "second\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "second stash"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act
    let asked = changes.run("git.drop-all-stashes", &[]);
    let shown = question(&changes);
    let labels = answer_labels(&changes);
    let default_is_cancel = is_safe_default(&changes, "Cancel");
    let confirmed = answer(&mut changes, "drop-all");
    changes.git.shell.finish_reading();
    let bar = changes.git.shell.repository().get("message").cloned().unwrap_or_default();
    let restore = changes.run("git.restore-dropped-stash", &[]);

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(shown.get("kind"), Some(&json!("git.drop-all-stashes")));
    assert_eq!(shown.get("title"), Some(&json!("Drop All Stashes")));
    let text = shown.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains('2'), "the number of stashes is named: {text}");
    assert_eq!(shown.get("itemCount"), Some(&json!(2)), "all stashes are listed");
    assert_eq!(labels, ["Drop All", "Cancel"]);
    assert!(default_is_cancel);
    assert!(matches!(confirmed, CommandOutcome::Completed), "{confirmed:?}");
    assert_eq!(stashes_of(&changes).len(), 0);
    assert_eq!(bar.get("action"), None, "Drop All has no Undo");
    assert!(matches!(restore, CommandOutcome::Failed { .. }), "{restore:?}");
}

/// Covers GITSTASH-025: a stash is named by its commit, not by its place in the list, so dropping an older stash's id removes that stash.
#[test]
fn drop_stash_when_an_older_stash_is_named_by_its_commit_should_remove_that_stash() {
    // Arrange
    let repository = repository_with_changes(&["a.txt", "b.txt"]);
    repository.write("a.txt", "first\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "first stash"]).expect("git works");
    let older = newest_stash(&repository);
    repository.write("b.txt", "second\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "second stash"]).expect("git works");
    let newer = newest_stash(&repository);
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.drop-stash", &[("stash", &older)]);
    answer(&mut changes, "drop");
    changes.git.shell.finish_reading();
    let stashes = stashes_of(&changes);

    // Assert
    assert_eq!(stashes.len(), 1);
    assert_eq!(stashes[0].get("id"), Some(&json!(newer)), "the newer stash stayed");
    assert_ne!(newer, older);
}

/// Covers GITSTASH-030 and GITSTASH-002: the state `git.stashes` lists the stashes newest first, each with its id, message, branch, date and number of
/// files, and `git.changes` shows the section with the number of stashes.
#[test]
fn stashes_when_listed_should_be_newest_first_with_their_fields() {
    // Arrange
    let repository = repository_with_changes(&["a.txt", "b.txt"]);
    repository.write("a.txt", "first\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "first stash"]).expect("git works");
    repository.write("b.txt", "second\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--message", "second stash"]).expect("git works");
    let ids: Vec<String> = repository.git(["stash", "list", "--format=%H"]).expect("git works").lines().map(str::to_owned).collect();
    let changes = window_with_repository(&repository);

    // Act
    let state = changes.git.state("git.stashes");
    let stashes = stashes_of(&changes);
    let section = changes.section("stashes", "label");
    let count = changes.section("stashes", "count");

    // Assert
    assert_eq!(state.get("stashCount"), Some(&json!(2)));
    assert_eq!(stashes.iter().filter_map(|entry| entry.get("id")?.as_str()).collect::<Vec<_>>(), ids.iter().map(String::as_str).collect::<Vec<_>>());
    let newest = &stashes[0];
    assert_eq!(newest.get("message"), Some(&json!("second stash")));
    assert_eq!(newest.get("branch"), Some(&json!("main")));
    assert_eq!(newest.get("fileCount"), Some(&json!(1)));
    assert!(newest.get("date").and_then(Value::as_str).is_some_and(|date| !date.is_empty()), "{newest}");
    assert_eq!(section, Some(json!("Stashes (2)")));
    assert_eq!(count, Some(json!(2)));
}

/// Covers GITBASE-050 and GITBASE-053: stashing asks about documents with unsaved changes that it reads, and Cancel starts nothing.
#[test]
fn stash_all_when_a_document_has_unsaved_changes_should_ask_first() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let document = shell.open_document(&work_path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.context.run_until_parked();

    // Act
    let asked = shell.run("git.stash-all", &[]);
    let shown = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let labels: Vec<String> =
        shown.get("answers").and_then(Value::as_array).into_iter().flatten().filter_map(|entry| entry.get("label")?.as_str().map(str::to_owned)).collect();
    shell.run("window.answer-question", &[("question", &shown.get("id").map_or_default(Value::to_string)), ("answer", "cancel")]);
    let after_cancel = shell.next_operation().is_some();
    shell.run("git.stash-all", &[]);
    let number = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default().get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", "dont-save")]);
    let started = shell.next_operation().map(|operation| operation.operation().clone());

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(shown.get("kind"), Some(&json!("git.save-before-stash")));
    assert_eq!(labels, ["Save and Stash", "Stash Without Saving", "Cancel"]);
    assert!(!after_cancel, "Cancel starts nothing");
    assert!(matches!(&started, Some(GitOperation::Stash { kind, .. }) if *kind == StashKind::All), "{started:?}");
}

/// Covers GITBASE-051: applying and popping a stash ask about unsaved documents always, even when the setting would save without asking.
#[test]
fn apply_stash_when_a_document_has_unsaved_changes_should_ask_although_the_setting_is_off() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        stashes: Override::Fixed(vec![Stash {
            id: "5478b3d420532cd6049f80d7c1bc3e39a8be4a50".to_owned(),
            subject: "On main: mine".to_owned(),
            message: "mine".to_owned(),
            branch: "main".to_owned(),
            date: "2026-12-21 09:29:03 +0200".to_owned(),
            timestamp: 1_800_000_000,
            place: "stash@{0}".to_owned(),
            base_commit: "16908a2237807f041f596c456f4598b23adef5a6".to_owned(),
            file_count: 1,
        }]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.context.update(|app| SettingsRegistry::set(app, &ASK_BEFORE_USING_UNSAVED_FILES, false));
    let document = shell.open_document(&work_path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.context.run_until_parked();

    // Act
    let apply = shell.run("git.apply-stash", &[("stash", "5478b3d420532cd6049f80d7c1bc3e39a8be4a50")]);
    let shown = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    shell.run("window.answer-question", &[("question", &shown.get("id").map_or_default(Value::to_string)), ("answer", "cancel")]);
    let pop = shell.run("git.pop-stash", &[("stash", "5478b3d420532cd6049f80d7c1bc3e39a8be4a50")]);
    let pop_shown = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();

    // Assert
    assert!(matches!(apply, CommandOutcome::Asked { .. }), "{apply:?}");
    assert_eq!(shown.get("kind"), Some(&json!("git.save-before-apply-stash")));
    assert_eq!(shown.get("itemCount"), Some(&json!(1)));
    assert!(matches!(pop, CommandOutcome::Asked { .. }), "{pop:?}");
    assert_eq!(pop_shown.get("kind"), Some(&json!("git.save-before-pop-stash")));
}

/// Runs a command on behalf of an agent, as `CommandDispatcher::run_for` does.
fn run_as_agent(app: &mut gpui::App, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
}

/// Covers GITBASE-087: agents may stash without a permission, while dropping stashes, applying and popping them need Discard Unsaved Work and open no
/// question while it is off.
#[test]
fn stash_commands_when_an_agent_runs_them_should_need_discard_unsaved_work_for_dropping_applying_and_popping() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let stash = Stash {
        id: "5478b3d420532cd6049f80d7c1bc3e39a8be4a50".to_owned(),
        subject: "On main: mine".to_owned(),
        message: "mine".to_owned(),
        branch: "main".to_owned(),
        date: "2026-12-21 09:29:03 +0200".to_owned(),
        timestamp: 1_800_000_000,
        place: "stash@{0}".to_owned(),
        base_commit: "16908a2237807f041f596c456f4598b23adef5a6".to_owned(),
        file_count: 1,
    };
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![modified("a.txt")]),
        stashes: Override::Fixed(vec![stash]),
        ..RepositorySnapshotOverrides::default()
    });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

    // Act
    let stash_outcome = shell.context.update(|app| run_as_agent(app, "git.stash-all", &[]));
    let stash_started = shell.next_operation().map(|operation| operation.operation().clone());
    let drop_outcome = shell.context.update(|app| run_as_agent(app, "git.drop-stash", &[("stash", "5478b3d420532cd6049f80d7c1bc3e39a8be4a50")]));
    let drop_question = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let apply_outcome = shell.context.update(|app| run_as_agent(app, "git.apply-stash", &[("stash", "5478b3d420532cd6049f80d7c1bc3e39a8be4a50")]));
    let pop_outcome = shell.context.update(|app| run_as_agent(app, "git.pop-stash", &[("stash", "5478b3d420532cd6049f80d7c1bc3e39a8be4a50")]));
    let drop_all = shell.context.update(|app| run_as_agent(app, "git.drop-all-stashes", &[]));

    // Assert
    assert!(matches!(stash_outcome, CommandOutcome::Started { .. }), "stashing is harmless: {stash_outcome:?}");
    assert!(matches!(stash_started, Some(GitOperation::Stash { .. })));
    for (outcome, case) in [(drop_outcome, "drop"), (apply_outcome, "apply"), (pop_outcome, "pop"), (drop_all, "drop-all")] {
        let message = if let CommandOutcome::Failed { message } = &outcome { message.clone() } else { String::new() };
        assert!(message.contains("Discard Unsaved Work") && message.contains("This did not run"), "case: {case}: {outcome:?}");
    }
    assert_eq!(drop_question.get("id"), Some(&Value::Null), "no question opens for a refused agent");
}

/// Covers GITSTASH-026 and GITSTASH-030: View Changes opens the stash's details window and reads its files through `git.commit-files`.
#[test]
fn view_stash_changes_when_run_should_open_the_details_window_and_read_its_files() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let stash_id = "5478b3d420532cd6049f80d7c1bc3e39a8be4a50";
    let base_commit = "16908a2237807f041f596c456f4598b23adef5a6";
    let stash = Stash {
        id: stash_id.to_owned(),
        subject: "On main: cart rounding\nsecond line".to_owned(),
        message: "cart rounding\nsecond line".to_owned(),
        branch: "main".to_owned(),
        date: "2026-12-21 09:29:03 +0200".to_owned(),
        timestamp: 1_800_000_000,
        place: "stash@{0}".to_owned(),
        base_commit: base_commit.to_owned(),
        file_count: 2,
    };
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        stashes: Override::Fixed(vec![stash]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    changes.git.shell.reader.answer_commit_files(
        stash_id,
        vec![
            CommitFile { path: RepositoryPath::from_bytes(b"src/a.txt".to_vec()), old_path: None, kind: ChangeKind::Modified },
            CommitFile { path: RepositoryPath::from_bytes(b"b.txt".to_vec()), old_path: None, kind: ChangeKind::Added },
            CommitFile {
                path: RepositoryPath::from_bytes(b"renamed.txt".to_vec()),
                old_path: Some(RepositoryPath::from_bytes(b"old.txt".to_vec())),
                kind: ChangeKind::Renamed,
            },
        ],
    );

    // Act
    let outcome = changes.run("git.view-stash-changes", &[("stash", stash_id)]);
    changes.git.window.run_until_parked();
    let files = changes.git.state("git.commit-files");
    let details = changes.git.state("git.stashes").get("details").cloned().unwrap_or_default();
    let docking = changes.git.state("shell.docking");
    let windows = docking.get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
    let details_window = windows.into_iter().find(|window| window.get("id") == Some(&json!("git-stash-details"))).unwrap_or_default();
    let title = changes.is_drawn("git-stash-details-title");

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(files.get("commit"), Some(&json!(stash_id)));
    let listed_files = files.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
    let listed: Vec<(&str, &str)> = listed_files.iter().filter_map(|file| Some((file.get("path")?.as_str()?, file.get("letter")?.as_str()?))).collect();
    assert_eq!(listed, [("b.txt", "A"), ("renamed.txt", "R"), ("src/a.txt", "M")]);
    let old_path = files.pointer("/files/1/oldPath").and_then(Value::as_str);
    assert_eq!(old_path, Some("old.txt"));
    assert_eq!(details.get("id"), Some(&json!(stash_id)));
    assert_eq!(details.get("firstLine"), Some(&json!("cart rounding")));
    assert_eq!(details.get("message"), Some(&json!("cart rounding\nsecond line")));
    assert_eq!(details.get("place"), Some(&json!("stash@{0}")));
    assert_eq!(details.get("baseCommit"), Some(&json!(base_commit)));
    assert_eq!(details.get("fileCount"), Some(&json!(2)));
    assert!(!details_window.is_null(), "the details tool window exists: {docking}");
    assert_eq!(details_window.get("isOpen"), Some(&json!(true)));
    assert!(title, "the details are drawn");
}

/// Covers GITHISTORY-091 and GITSTASH-026: the installed Git reports the files of a commit with their letters and old paths, and those of a stash,
/// new files included.
#[test]
fn read_commit_files_when_given_a_commit_or_stash_should_name_each_file_with_its_letter() {
    // Arrange: a commit that modifies, adds, deletes and renames files.
    let repository = repository_with_changes(&["changed.txt", "deleted.txt", "renamed.txt"]);
    repository.write("changed.txt", "changed\n").expect("the folder is writable");
    fs::remove_file(repository.path("deleted.txt")).expect("the file is there");
    repository.write("added.txt", "added\n").expect("the folder is writable");
    fs::rename(repository.path("renamed.txt"), repository.path("moved.txt")).expect("the file moves");
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "changes"]).expect("git works");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
    // A stash with a changed file and a new file.
    repository.write("changed.txt", "stashed\n").expect("the folder is writable");
    repository.write("new-in-stash.txt", "new\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--include-untracked", "--message", "mine"]).expect("git works");
    let stash = newest_stash(&repository);
    let program = repository.program();

    // Act
    let commit_files = program.read_commit_files(&repository.folder(), &commit).expect("the commit is read");
    let stash_files = program.read_commit_files(&repository.folder(), &stash).expect("the stash is read");

    // Assert
    let letter = |kind: ChangeKind| match kind {
        ChangeKind::Added | ChangeKind::Copied => "A",
        ChangeKind::Deleted => "D",
        ChangeKind::Renamed => "R",
        ChangeKind::Modified | ChangeKind::InConflict(_) => "M",
    };
    let listed = |files: &[CommitFile]| {
        files.iter().map(|file| (file.path.to_text(), letter(file.kind).to_owned(), file.old_path.as_ref().map(RepositoryPath::to_text))).collect::<Vec<_>>()
    };
    let commit_listed = listed(&commit_files);
    assert!(commit_listed.contains(&("added.txt".to_owned(), "A".to_owned(), None)), "{commit_listed:?}");
    assert!(commit_listed.contains(&("changed.txt".to_owned(), "M".to_owned(), None)), "{commit_listed:?}");
    assert!(commit_listed.contains(&("deleted.txt".to_owned(), "D".to_owned(), None)), "{commit_listed:?}");
    assert!(commit_listed.contains(&("moved.txt".to_owned(), "R".to_owned(), Some("renamed.txt".to_owned()))), "{commit_listed:?}");
    let stash_listed = listed(&stash_files);
    assert!(stash_listed.contains(&("changed.txt".to_owned(), "M".to_owned(), None)), "{stash_listed:?}");
    assert!(stash_listed.contains(&("new-in-stash.txt".to_owned(), "A".to_owned(), None)), "{stash_listed:?}");
}

/// Covers GITBASE-063: when the stashes changed while the question to drop them all was open, nothing is dropped and the question is shown again with
/// the new number.
#[test]
fn drop_all_stashes_when_the_list_changed_meanwhile_should_ask_again() {
    // Arrange
    let stash_one = Stash {
        id: "one".to_owned(),
        subject: "On main: one".to_owned(),
        message: "one".to_owned(),
        branch: "main".to_owned(),
        date: "2026-12-21 09:29:03 +0200".to_owned(),
        timestamp: 1_800_000_000,
        place: "stash@{0}".to_owned(),
        base_commit: "16908a2237807f041f596c456f4598b23adef5a6".to_owned(),
        file_count: 1,
    };
    let mut stash_two = stash_one.clone();
    stash_two.id = "two".to_owned();
    stash_two.message = "two".to_owned();
    stash_two.subject = "On main: two".to_owned();
    let snapshot_with = |stashes: Vec<Stash>| {
        let mut snapshot_fixture = RepositorySnapshotFixture::default();
        snapshot_fixture.create_with(RepositorySnapshotOverrides {
            top_folder: Override::Fixed(work_folder()),
            commit: Override::Fixed(Some("16908a2237807f041f596c456f4598b23adef5a6".to_owned())),
            files: Override::Fixed(Vec::new()),
            stashes: Override::Fixed(stashes),
            ..RepositorySnapshotOverrides::default()
        })
    };
    let mut shell = GitShell::with_snapshot(&snapshot_with(vec![stash_one.clone()])).expect("the repository is read");
    let asked = shell.run("git.drop-all-stashes", &[]);
    let first = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();

    // Act: another stash appears while the question is open, then the answer comes.
    shell.refresh();
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_with(vec![stash_two, stash_one])))).expect("the repository is read");
    let number = first.get("id").map_or_default(Value::to_string);
    let answered = shell.run("window.answer-question", &[("question", &number), ("answer", "drop-all")]);
    let second = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let started = shell.next_operation().is_some();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(first.get("itemCount"), Some(&json!(1)));
    assert!(matches!(answered, CommandOutcome::Asked { .. }), "the question opens again: {answered:?}");
    assert_eq!(second.get("kind"), Some(&json!("git.drop-all-stashes")));
    assert_eq!(second.get("itemCount"), Some(&json!(2)), "with the new number of stashes");
    assert_ne!(first.get("id"), second.get("id"));
    assert!(!started, "nothing was dropped meanwhile");
}

/// Covers GITBASE-050 and GITBASE-053: with the setting off, stashing saves the unsaved documents without asking and starts.
#[test]
fn stash_all_when_the_ask_setting_is_off_should_save_and_start_without_asking() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.context.update(|app| SettingsRegistry::set(app, &ASK_BEFORE_USING_UNSAVED_FILES, false));
    let document = shell.open_document(&work_path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.context.run_until_parked();

    // Act
    let outcome = shell.run("git.stash-all", &[]);
    let shown = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let started = shell.next_operation().map(|operation| operation.operation().clone());

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shown.get("id"), Some(&Value::Null), "no question was asked");
    assert!(matches!(started, Some(GitOperation::Stash { .. })), "{started:?}");
    assert!(!shell.context.read(|app| document.read(app).has_unsaved_changes()), "the document was saved");
}

/// Covers GITBASE-099: stashing leaves the temporary files of a save that was cut off on the disk and out of the stash.
#[test]
fn stash_all_when_a_save_left_a_temporary_file_should_leave_it_out_and_on_disk() {
    use rustide_git::OperationOutcome;
    use rustide_platform::fixtures::{SaveStep, start_whole_file};

    // Arrange
    let repository = repository_with_changes(&["a.txt"]);
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    let temporary = start_whole_file(&repository.path("notes.txt"), b"what the user wrote", SaveStep::PartlyWritten).expect("the save starts");
    let temporary_path = temporary.temporary_path().to_path_buf();
    let temporary_name = temporary_path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());

    // Act
    let running = rustide_git::OperationRunner::start_operation(
        &repository.program(),
        &repository.folder(),
        GitOperation::Stash { message: "mine".to_owned(), kind: StashKind::All },
    );
    let outcome = running.outcome.recv_blocking().ok();
    let stash_names = repository.git(["stash", "show", "--name-only", "--include-untracked", "stash@{0}"]).expect("git works");

    // Assert
    assert_eq!(outcome, Some(OperationOutcome::Succeeded { commit: None }));
    assert!(temporary_path.is_file(), "the temporary file stays on disk");
    assert!(stash_names.contains("a.txt") && !stash_names.contains(&temporary_name), "the temporary file stayed out: {stash_names} / {temporary_name}");
}

/// Covers GITHISTORY-091 and GITSTASH-030: the command `git.commit-files` reads the files of the commit it names with the reader and shows them in the
/// long state `git.commit-files`.
#[test]
fn commit_files_when_run_should_read_the_files_of_the_named_commit_into_its_state() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(Vec::new()),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let commit = "16908a2237807f041f596c456f4598b23adef5a6";
    shell.reader.answer_commit_files(
        commit,
        vec![
            CommitFile {
                path: RepositoryPath::from_bytes(b"src/old.txt".to_vec()),
                old_path: Some(RepositoryPath::from_bytes(b"src/older.txt".to_vec())),
                kind: ChangeKind::Renamed,
            },
            CommitFile { path: RepositoryPath::from_bytes(b"new.txt".to_vec()), old_path: None, kind: ChangeKind::Added },
        ],
    );

    // Act
    let outcome = shell.run("git.commit-files", &[("commit", commit)]);
    shell.context.run_until_parked();
    let state = shell.context.read(|app| StateRegistry::read(app, "git.commit-files")).unwrap_or_default();
    let reads = shell.reader.commit_file_reads();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(reads, vec![(work_folder(), commit.to_owned())], "the reader was asked for the named commit");
    assert_eq!(state.get("commit"), Some(&json!(commit)));
    assert_eq!(state.get("fileCount"), Some(&json!(2)));
    let files = state.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].get("path"), Some(&json!("new.txt")), "files are sorted by path");
    assert_eq!(files[0].get("letter"), Some(&json!("A")));
    assert_eq!(files[1].get("path"), Some(&json!("src/old.txt")));
    assert_eq!(files[1].get("letter"), Some(&json!("R")));
    assert_eq!(files[1].get("oldPath"), Some(&json!("src/older.txt")));
}
