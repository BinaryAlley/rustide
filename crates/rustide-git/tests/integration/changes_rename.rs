//! Behavior tests for renamed files and the offer to stage the rename (specs/git/git-changes.md, GITCHANGES-066).

use rustide_commands::CommandOutcome;
use rustide_git::{ChangeKind, ChangeSection, ChangedFile, GitOperation, RepositoryPath};
use rustide_user_interface::RenamedFiles;
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, snapshot_with},
    git_shell::{PAUSE, changed, work_path},
};

/// Returns a deleted file in Changes.
fn deleted(path: &str) -> ChangedFile {
    changed(path, ChangeSection::Changes, ChangeKind::Deleted)
}

/// Returns a new file in Changes.
fn added(path: &str) -> ChangedFile {
    changed(path, ChangeSection::Changes, ChangeKind::Added)
}

/// Returns the message bar as `git.repository` shows it.
fn bar_message(changes: &ChangesWindow) -> Value {
    changes.git.shell.repository().pointer("/message").cloned().unwrap_or(Value::Null)
}

/// Reports that `old` was renamed to `new` in Rustide, lets the pause pass, and answers the read that follows with `files`.
///
/// # Panics
///
/// Panics when no read was waiting for the answer, which makes the test fail.
#[expect(clippy::panic, reason = "a rename that starts no read must fail the test that reports it")]
fn report_rename(changes: &mut ChangesWindow, old: &str, new: &str, files: Vec<ChangedFile>) {
    let old_path = work_path(old);
    let new_path = work_path(new);
    changes.git.shell.context.update(|app| RenamedFiles::report(app, &old_path, &new_path));
    changes.git.shell.pass(PAUSE);
    changes
        .git
        .shell
        .answer_next(rustide_git::RepositoryReading::Ready(Box::new(snapshot_with(files))))
        .unwrap_or_else(|problem| panic!("the repository is read: {problem}"));
}

/// Covers GITCHANGES-066: when Rustide renamed a file and both names are changes, the message bar says so and offers "Stage the Rename", which stages both
/// names, and the offer goes away once the rename is staged.
#[test]
fn rename_when_both_names_are_changes_should_show_the_offer_and_stage_both_from_its_link() {
    // Arrange
    let files = vec![deleted("old.txt"), added("new.txt")];
    let mut changes = ChangesWindow::with_files(files.clone()).expect("the window opens");

    // Act
    report_rename(&mut changes, "old.txt", "new.txt", files);
    let message = bar_message(&changes);
    let is_action_drawn = changes.is_drawn("git-message-bar-action");
    changes.click("git-message-bar-action");
    let started = changes.git.shell.next_operation().expect("the link starts the stage");
    let operation = started.operation().clone();

    // Assert
    assert_eq!(message.get("kind"), Some(&json!("information")), "{message}");
    let text = message.get("text").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("old.txt") && text.contains("new.txt"), "the text names both: {text}");
    let action = message.get("action").cloned().unwrap_or_default();
    assert_eq!(action.get("label"), Some(&json!("Stage the Rename")));
    assert_eq!(action.get("command"), Some(&json!("git.stage-rename")));
    let old_path = work_path("old.txt").to_string_lossy().into_owned();
    let new_path = work_path("new.txt").to_string_lossy().into_owned();
    assert_eq!(action.pointer("/arguments/oldPath"), Some(&json!(old_path.as_str())), "{action}");
    assert_eq!(action.pointer("/arguments/path"), Some(&json!(new_path.as_str())), "{action}");
    assert!(is_action_drawn, "the link is drawn in the message bar");
    let expected = vec![RepositoryPath::from_bytes(b"new.txt".to_vec()), RepositoryPath::from_bytes(b"old.txt".to_vec())];
    assert_eq!(operation, GitOperation::Stage { paths: expected }, "both names are staged");

    // Act: the rename is staged now
    let staged =
        vec![ChangedFile { old_path: Some(RepositoryPath::from_bytes(b"old.txt".to_vec())), ..changed("new.txt", ChangeSection::Staged, ChangeKind::Renamed) }];
    assert!(started.end(rustide_git::OperationOutcome::Succeeded { commit: None }), "the stage ends");
    let _answered = changes.git.shell.answer_reads(&snapshot_with(staged));

    // Assert
    assert_eq!(bar_message(&changes), Value::Null, "the offer goes away once the rename is staged");
    assert!(!changes.is_drawn("git-message-bar-action"));
}

/// Covers GITCHANGES-066: the command stages the rename without arguments from the rename Rustide made, and a rename that Git already reports can be staged
/// through the same offer.
#[test]
fn stage_rename_when_run_without_arguments_should_stage_the_pending_rename_and_work_for_a_rename_git_reports() {
    // Arrange
    let files = vec![deleted("old.txt"), added("new.txt")];
    let mut changes = ChangesWindow::with_files(files.clone()).expect("the window opens");
    report_rename(&mut changes, "old.txt", "new.txt", files);

    // Act
    let outcome = changes.run("git.stage-rename", &[]);
    let operation = changes.git.shell.next_operation().map(|operation| operation.operation().clone());

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let expected = vec![RepositoryPath::from_bytes(b"new.txt".to_vec()), RepositoryPath::from_bytes(b"old.txt".to_vec())];
    assert_eq!(operation, Some(GitOperation::Stage { paths: expected }));

    // Arrange: Git reports the rename itself
    let reported = vec![ChangedFile {
        old_path: Some(RepositoryPath::from_bytes(b"old.txt".to_vec())),
        ..changed("new.txt", ChangeSection::Changes, ChangeKind::Renamed)
    }];
    let mut git_rename = ChangesWindow::with_files(reported.clone()).expect("the window opens");

    // Act
    report_rename(&mut git_rename, "old.txt", "new.txt", reported);
    let message = bar_message(&git_rename);

    // Assert
    assert_eq!(message.get("action").and_then(|action| action.get("command")), Some(&json!("git.stage-rename")), "{message}");
}

/// Covers GITCHANGES-066: no offer is shown when the two names are not a deletion and an addition, and the command says why it cannot stage a rename that
/// is not one.
#[test]
fn rename_when_the_files_are_not_a_rename_should_not_offer_and_the_command_should_fail() {
    // Arrange
    let files = vec![changed("old.txt", ChangeSection::Changes, ChangeKind::Modified), added("new.txt")];
    let mut changes = ChangesWindow::with_files(files.clone()).expect("the window opens");

    // Act
    report_rename(&mut changes, "old.txt", "new.txt", files);
    let bar = bar_message(&changes);
    let old_path = work_path("old.txt").to_string_lossy().into_owned();
    let new_path = work_path("new.txt").to_string_lossy().into_owned();
    let outcome = changes.run("git.stage-rename", &[("oldPath", &old_path), ("path", &new_path)]);

    // Assert
    assert!(bar.get("action").is_none_or(|action| action.get("command") != Some(&json!("git.stage-rename"))), "{bar}");
    match outcome {
        CommandOutcome::Failed { message } => assert!(message.contains("old.txt"), "names the unchanged file: {message}"),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("staging a rename that is none is refused: {other:?}"),
    }
    assert!(changes.git.shell.next_operation().is_none());
}
