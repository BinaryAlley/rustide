//! Integration tests for the operations of stage 2 of the Git tooling with the installed Git: undoing changes, ignoring and untracking files, deleting a
//! new file and amending the last commit (specs/git/git-changes.md, GITCHANGES-062, GITCHANGES-065, GITCHANGES-070 to GITCHANGES-074, GITCHANGES-083).

use std::{fs, io};

use rustide_git::{ChangeKind, ChangeSection, CommitScope, FailureReason, GitOperation, OperationOutcome, RepositoryPath, fixtures::TestRepository};
use rustide_platform::fixtures::recycle_bin_in;

use crate::{
    git_operations::repository_with,
    reading::{File, file, files, snapshot},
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

/// Returns whether `path` is in `repository`'s test recycle bin, as a name that contains `name`.
fn is_in_bin(repository: &TestRepository, name: &str) -> bool {
    let files_folder = repository.root().join("trash").join("files");
    fs::read_dir(files_folder).is_ok_and(|mut entries| entries.any(|entry| entry.is_ok_and(|entry| entry.file_name().to_string_lossy().contains(name))))
}

/// Returns `name` below the repository as it is on disk, or `None` when it is gone.
fn read_file(repository: &TestRepository, name: &str) -> Option<String> {
    fs::read_to_string(repository.path(name)).ok()
}

/// Covers GITCHANGES-062: a modified file goes back to its content in the last commit, a deleted file comes back, and a new file goes to the recycle bin.
#[test]
fn start_operation_when_undoing_changes_should_restore_tracked_files_and_delete_new_ones() {
    // Arrange
    let repository = repository_with(&["modified.txt", "deleted.txt"]).expect("git works");
    repository.write("modified.txt", "changed\n").expect("the folder is writable");
    fs::remove_file(repository.path("deleted.txt")).expect("the file is there");
    repository.write("new.txt", "new\n").expect("the folder is writable");

    // Act
    let outcome = run_in_bin(&repository, GitOperation::UndoChanges { restore: paths(&["modified.txt", "deleted.txt"]), delete: paths(&["new.txt"]) });

    // Assert
    assert_eq!(outcome, Some(OperationOutcome::Succeeded { commit: None }));
    assert_eq!(read_file(&repository, "modified.txt").as_deref(), Some("the text of modified.txt\n"));
    assert_eq!(read_file(&repository, "deleted.txt").as_deref(), Some("the text of deleted.txt\n"));
    assert_eq!(read_file(&repository, "new.txt"), None);
    assert!(is_in_bin(&repository, "new.txt"), "the new file went to the recycle bin");
    assert_eq!(files(&snapshot(&repository).expect("the repository reads")), Vec::<File>::new());
}

/// Covers GITCHANGES-062: a file that was staged and changed again goes back to its staged content, not to the last commit.
#[test]
fn start_operation_when_undoing_a_staged_change_should_restore_the_staged_content() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    repository.write("a.txt", "staged\n").expect("the folder is writable");
    repository.git(["add", "a.txt"]).expect("git works");
    repository.write("a.txt", "changed after staging\n").expect("the folder is writable");

    // Act
    let outcome = run_in_bin(&repository, GitOperation::UndoChanges { restore: paths(&["a.txt"]), delete: Vec::new() });

    // Assert
    assert_eq!(outcome, Some(OperationOutcome::Succeeded { commit: None }));
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("staged\n"));
    assert_eq!(files(&snapshot(&repository).expect("the repository reads")), vec![file("a.txt", ChangeSection::Staged, ChangeKind::Modified)]);
}

/// Covers GITCHANGES-065: Ignore and Untrack adds the file's path to `.gitignore`, stops tracking it without deleting it, and leaves `.gitignore` and the
/// deletion staged.
#[test]
fn start_operation_when_ignoring_and_untracking_should_add_to_gitignore_and_stop_tracking() {
    // Arrange
    let repository = repository_with(&["secret.txt", "other.txt"]).expect("git works");
    repository.write("secret.txt", "changed\n").expect("the folder is writable");

    // Act
    let outcome = run_in_bin(&repository, GitOperation::Ignore { entries: vec!["/secret.txt".to_owned()], untrack: Some(paths(&["secret.txt"])[0].clone()) });

    // Assert
    assert_eq!(outcome, Some(OperationOutcome::Succeeded { commit: None }));
    assert_eq!(fs::read_to_string(repository.path(".gitignore")).ok().as_deref(), Some("/secret.txt\n"));
    assert_eq!(read_file(&repository, "secret.txt").as_deref(), Some("changed\n"), "the file stays on disk");
    let found = files(&snapshot(&repository).expect("the repository reads"));
    assert!(found.contains(&file(".gitignore", ChangeSection::Changes, ChangeKind::Added)), "{found:?}");
    assert!(found.contains(&file("secret.txt", ChangeSection::Staged, ChangeKind::Deleted)), "{found:?}");
}

/// Covers GITCHANGES-083: ignoring a local item or an extension adds the path or the pattern to `.gitignore`, creating it when it does not exist yet and
/// keeping lines that are there already.
#[test]
fn start_operation_when_ignoring_a_path_or_extension_should_keep_what_gitignore_holds() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    repository.write(".gitignore", "bin/\n").expect("the folder is writable");

    // Act
    let first = run_in_bin(&repository, GitOperation::Ignore { entries: vec!["/logs/app.log".to_owned()], untrack: None });
    let second = run_in_bin(&repository, GitOperation::Ignore { entries: vec!["*.log".to_owned()], untrack: None });

    // Assert
    assert_eq!((first, second), (Some(OperationOutcome::Succeeded { commit: None }), Some(OperationOutcome::Succeeded { commit: None })));
    assert_eq!(fs::read_to_string(repository.path(".gitignore")).ok().as_deref(), Some("bin/\n/logs/app.log\n*.log\n"));
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("the text of a.txt\n"), "nothing else changed");
}

/// Covers GITCHANGES-083: deleting a new file puts it into the recycle bin and leaves the repository clean.
#[test]
fn start_operation_when_deleting_a_new_file_should_move_it_to_the_recycle_bin() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("new.txt", "new\n").expect("the folder is writable");

    // Act
    let outcome = run_in_bin(&repository, GitOperation::DeleteFile { path: paths(&["new.txt"])[0].clone() });

    // Assert
    assert_eq!(outcome, Some(OperationOutcome::Succeeded { commit: None }));
    assert_eq!(read_file(&repository, "new.txt"), None);
    assert!(is_in_bin(&repository, "new.txt"));
}

/// Covers GITCHANGES-070, GITCHANGES-071 and GITCHANGES-072: amending replaces the last commit with its message and the newly staged content, and works
/// with no new changes too, so that only the message changes.
#[test]
fn start_operation_when_amending_should_replace_the_last_commit() {
    // Arrange
    let repository = repository_with(&["a.txt", "b.txt"]).expect("git works");
    repository.write("b.txt", "staged for the amend\n").expect("the folder is writable");
    repository.git(["add", "b.txt"]).expect("git works");
    let before = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let count_before = repository.git(["rev-list", "--count", "HEAD"]).expect("git works");

    // Act
    let amended = run_in_bin(&repository, GitOperation::Amend { message: "A new message".to_owned(), scope: CommitScope::Staged });
    let after = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let message = repository.git(["log", "-1", "--format=%s"]).expect("git works");
    let body = repository.git(["show", ":b.txt"]).expect("git works");
    let only_message = run_in_bin(&repository, GitOperation::Amend { message: "Only the message".to_owned(), scope: CommitScope::AllChanges });

    // Assert
    assert!(matches!(amended, Some(OperationOutcome::Succeeded { commit: Some(_) })), "{amended:?}");
    assert_ne!(after, before);
    assert_eq!(message, "A new message");
    assert_eq!(body, "staged for the amend");
    assert_eq!(repository.git(["rev-list", "--count", "HEAD"]).ok(), Some(count_before), "no new commit was added");
    assert!(matches!(only_message, Some(OperationOutcome::Succeeded { commit: Some(_) })), "{only_message:?}");
    assert_eq!(repository.git(["log", "-1", "--format=%s"]).ok().as_deref(), Some("Only the message"));
}

/// Covers GITCHANGES-074: Git's failure to amend without a commit is reported like any other failure, and leaves the repository as it was.
#[test]
fn start_operation_when_amending_without_a_commit_should_report_the_failure() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("a.txt", "one\n").expect("the folder is writable");

    // Act
    let outcome = run_in_bin(&repository, GitOperation::Amend { message: "second".to_owned(), scope: CommitScope::Staged });

    // Assert
    match outcome {
        Some(OperationOutcome::Failed { reason, message }) => {
            assert_eq!(reason, FailureReason::Other);
            assert_ne!(message.as_str(), "");
        }
        other => panic!("the amend fails without a commit: {other:?}"),
    }
    assert!(repository.git(["rev-parse", "--verify", "HEAD"]).is_err(), "no commit was created");
}

/// Runs `operation` and returns why it failed, if it did.
fn failure_of(outcome: Option<OperationOutcome>) -> io::Result<String> {
    match outcome {
        Some(OperationOutcome::Failed { message, .. }) => Ok(message.as_str().to_owned()),
        other => Err(io::Error::other(format!("unexpected outcome: {other:?}"))),
    }
}

/// Covers GITCHANGES-065: Git's refusal to remove a file from the index is reported, and `.gitignore` is left as it was.
#[test]
fn start_operation_when_ignoring_with_a_locked_index_should_fail_and_change_nothing() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    fs::write(repository.path(".git/index.lock"), "").expect("the lock file can be written");

    // Act
    let outcome = run_in_bin(&repository, GitOperation::Ignore { entries: vec!["/a.txt".to_owned()], untrack: Some(paths(&["a.txt"])[0].clone()) });

    // Assert
    let message = failure_of(outcome).expect("the operation fails");
    assert_ne!(message, "");
    assert_eq!(read_file(&repository, ".gitignore"), None, "nothing was written to .gitignore");
}

/// Covers GITCHANGES-062 and GITLINK-027: undoing changes brings back a file that is no text, one that is larger than the versions that are read, and one that
/// is gone, byte for byte.
#[test]
fn start_operation_when_undoing_files_without_a_readable_text_should_restore_their_bytes() {
    // Arrange
    let picture: &[u8] = b"\x89PNG\r\n\x1A\n\0\0\xFF";
    let large = "x".repeat(rustide_user_interface::MAXIMUM_CHANGE_MARK_BYTES.saturating_add(1));
    let committed = [("picture.png", picture), ("large.txt", large.as_bytes()), ("gone.png", picture)];
    let repository = TestRepository::new().expect("git works");
    for (name, bytes) in committed {
        fs::write(repository.path(name), bytes).expect("the folder is writable");
    }
    repository.commit_file("note.txt", "note\n").expect("git works");
    repository.write("picture.png", "changed").expect("the folder is writable");
    repository.write("large.txt", "changed").expect("the folder is writable");
    fs::remove_file(repository.path("gone.png")).expect("the file is there");

    // Act
    let restore = paths(&committed.map(|(name, _)| name));
    let outcome = run_in_bin(&repository, GitOperation::UndoChanges { restore, delete: Vec::new() });

    // Assert
    assert_eq!(outcome, Some(OperationOutcome::Succeeded { commit: None }));
    for (name, bytes) in committed {
        assert!(fs::read(repository.path(name)).is_ok_and(|restored| restored == bytes), "case: {name}");
    }
}
