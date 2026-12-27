//! Integration tests for [`GitProgram`] as an [`OperationRunner`]: what its operations do to a real repository, and what they leave alone.

use std::{fs, future, io, path::Path, pin::pin, task::Poll};

use rustide_git::{
    ChangeKind, ChangeSection, CommitScope, FailureReason, GitMessage, GitOperation, GitProgram, IdentityScope, OperationOutcome, OperationRunner as _,
    RepositoryPath, RunningOperation, fixtures::TestRepository,
};
use rustide_platform::{FolderDepth, FolderWatch};

use crate::reading::{File, file, files, snapshot};

/// Runs `operation` in `repository` with `program` and waits for its outcome, which is `None` when it ended without one.
pub(crate) fn run_with(program: &GitProgram, repository: &TestRepository, operation: GitOperation) -> Option<OperationOutcome> {
    let running = program.start_operation(&repository.folder(), operation);
    running.outcome.recv_blocking().ok()
}

/// Runs `operation` in `repository` and waits for its outcome.
pub(crate) fn run(repository: &TestRepository, operation: GitOperation) -> Option<OperationOutcome> {
    run_with(&repository.program(), repository, operation)
}

/// Returns the paths with these names.
fn paths(names: &[&str]) -> Vec<RepositoryPath> {
    names.iter().map(|name| RepositoryPath::from_bytes(name.as_bytes().to_vec())).collect()
}

/// Returns a commit of `scope` with `message`.
pub(crate) fn commit(message: &str, scope: CommitScope) -> GitOperation {
    GitOperation::Commit { message: message.to_owned(), scope }
}

/// Returns the files of `repository` as they are now.
///
/// # Errors
///
/// Returns what was read instead when the repository is not ready.
fn files_now(repository: &TestRepository) -> Result<Vec<File>, String> {
    snapshot(repository).map(|read| files(&read))
}

/// Returns why an operation failed and what it said, or `None` when it did not fail.
pub(crate) fn failure(outcome: Option<OperationOutcome>) -> Option<(FailureReason, GitMessage)> {
    match outcome {
        Some(OperationOutcome::Failed { reason, message }) => Some((reason, message)),
        Some(OperationOutcome::Succeeded { .. } | OperationOutcome::Reported { .. } | OperationOutcome::Stopped | OperationOutcome::Cancelled) | None => None,
    }
}

/// The outcome of an operation that makes no commit.
const DONE: OperationOutcome = OperationOutcome::Succeeded { commit: None };

/// Makes a repository with a commit that holds `names`.
///
/// # Errors
///
/// Returns what failed.
pub(crate) fn repository_with(names: &[&str]) -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    for name in names {
        repository.write(name, &format!("the text of {name}\n"))?;
    }
    repository.git(["add", "--all"])?;
    repository.git(["commit", "--quiet", "--message", "start"])?;
    Ok(repository)
}

/// Writes the hook `name`, which runs `script`.
///
/// # Errors
///
/// Returns why it could not be written.
fn write_hook(repository: &TestRepository, name: &str, script: &str) -> io::Result<()> {
    repository.write(&format!(".git/hooks/{name}"), &format!("#!/bin/sh\n{script}\n"))?;
    make_executable(&repository.path(&format!(".git/hooks/{name}")))
}

/// Makes the file at `path` a program. Windows needs nothing for that.
#[cfg(windows)]
fn make_executable(path: &Path) -> io::Result<()> {
    fs::metadata(path).map(drop)
}

/// Makes the file at `path` a program.
#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// Covers GITCHANGES-060: modified, new and deleted files are staged as they are on disk, and others are left alone.
#[test]
fn start_operation_when_staging_should_put_the_files_as_they_are_into_the_next_commit() {
    // Arrange
    let repository = repository_with(&["changed.txt", "deleted.txt", "other.txt"]).expect("git works");
    repository.write("changed.txt", "changed\n").expect("the folder is writable");
    repository.write("other.txt", "changed\n").expect("the folder is writable");
    repository.write("new folder/new.txt", "new\n").expect("the folder is writable");
    fs::remove_file(repository.path("deleted.txt")).expect("the file is there");

    // Act
    let outcome = run(&repository, GitOperation::Stage { paths: paths(&["changed.txt", "deleted.txt", "new folder/new.txt"]) });

    // Assert
    assert_eq!(outcome, Some(DONE));
    assert_eq!(
        files_now(&repository),
        Ok(vec![
            file("changed.txt", ChangeSection::Staged, ChangeKind::Modified),
            file("deleted.txt", ChangeSection::Staged, ChangeKind::Deleted),
            file("new folder/new.txt", ChangeSection::Staged, ChangeKind::Added),
            file("other.txt", ChangeSection::Changes, ChangeKind::Modified),
        ])
    );
}

/// A file's name can look like a pattern or an option of Git, or be very long, and must then mean that one file.
#[test]
fn start_operation_when_names_are_unusual_should_take_them_literally() {
    // Arrange
    // Windows limits paths to 260 characters unless a program asks for more.
    let long = format!("{}deep.txt", ["a", "b", "c", "d", "e"].map(|letter| letter.repeat(60) + "/").concat());
    let cases = ["[ab].txt", "-v", "#1.txt", "!a.txt", "--all", "a b.txt", long.as_str()];

    for name in cases {
        let repository = repository_with(&["start.txt"]).expect("git works");
        for other in ["a.txt", "b.txt", name] {
            repository.write(other, "new\n").expect("the folder is writable");
        }

        // Act
        let staged = run(&repository, GitOperation::Stage { paths: paths(&[name]) });
        let after_staging = files_now(&repository).expect("the repository can be read");
        let unstaged = run(&repository, GitOperation::Unstage { paths: paths(&[name]) });
        let after_unstaging = files_now(&repository).expect("the repository can be read");

        // Assert
        let in_next_commit: Vec<File> = after_staging.into_iter().filter(|(_, _, section, _)| *section == ChangeSection::Staged).collect();
        assert_eq!((staged, unstaged), (Some(DONE), Some(DONE)), "case: {name}");
        assert_eq!(in_next_commit, [file(name, ChangeSection::Staged, ChangeKind::Added)], "case: {name}");
        assert!(after_unstaging.iter().all(|(_, _, section, _)| *section == ChangeSection::Changes), "case: {name}: {after_unstaging:?}");
    }
}

/// Covers GITBASE-020 for staging: the names of all these files are longer than any command line may be.
#[test]
fn start_operation_when_there_are_very_many_files_should_stage_and_unstage_them_all() {
    // Arrange
    let repository = repository_with(&["start.txt"]).expect("git works");
    let names: Vec<String> = (0..1_500).map(|number| format!("{}/{number}.txt", "folder ".repeat(10).trim_end())).collect();
    for name in &names {
        repository.write(name, "new\n").expect("the folder is writable");
    }
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let count_staged = || files_now(&repository).map(|now| now.iter().filter(|(_, _, section, _)| *section == ChangeSection::Staged).count());

    // Act
    let staged = run(&repository, GitOperation::Stage { paths: paths(&names) });
    let after_staging = count_staged();
    let unstaged = run(&repository, GitOperation::Unstage { paths: paths(&names) });

    // Assert
    assert_eq!((staged, unstaged), (Some(DONE), Some(DONE)));
    assert_eq!((after_staging, count_staged()), (Ok(names.len()), Ok(0)));
}

/// Covers GITBASE-035: what Git says is passed on.
#[test]
fn start_operation_when_a_file_is_not_there_any_more_should_fail_with_its_name() {
    // Arrange
    let repository = repository_with(&["start.txt"]).expect("git works");

    // Act
    let outcome = run(&repository, GitOperation::Stage { paths: paths(&["vanished.txt"]) });

    // Assert
    let (reason, message) = failure(outcome).expect("there is no such file");
    assert_eq!(reason, FailureReason::Other);
    assert!(message.as_str().contains("vanished.txt"), "{}", message.as_str());
}

/// Covers GITCONFLICT-021: the mark that Git leaves in a file in conflict is found, its line is named, and nothing is staged.
#[test]
fn start_operation_when_a_file_still_holds_conflict_markers_should_refuse_to_stage_it() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    repository.git(["checkout", "--quiet", "-b", "topic"]).expect("git works");
    repository.commit_file("a.txt", "first\nsecond\ntopic\n").expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.commit_file("a.txt", "first\nsecond\nmain\n").expect("git works");
    repository.git(["merge", "topic"]).expect_err("both changed the line");
    repository.write("other.txt", "new\n").expect("the folder is writable");
    let text = fs::read_to_string(repository.path("a.txt")).expect("the file is there");
    let line = text.lines().position(|line| line.starts_with("<<<<<<<")).map_or(0, |index| index + 1);
    let before = files_now(&repository);

    // Act
    let refused = run(&repository, GitOperation::Stage { paths: paths(&["a.txt", "other.txt"]) });
    let after_refusing = files_now(&repository);
    repository.write("a.txt", "first\nsecond\nboth\n").expect("the folder is writable");
    let resolved = run(&repository, GitOperation::Stage { paths: paths(&["a.txt"]) });

    // Assert
    let (_, message) = failure(refused).expect("the file still holds markers");
    assert!(line > 0, "git left markers: {text}");
    assert!(message.as_str().contains("a.txt") && message.as_str().contains(&line.to_string()), "line {line}: {}", message.as_str());
    assert_eq!(after_refusing, before);
    assert_eq!(resolved, Some(DONE));
    let sections: Vec<ChangeSection> = files_now(&repository).expect("the repository can be read").iter().map(|(_, _, section, _)| *section).collect();
    assert!(!sections.contains(&ChangeSection::Unmerged), "{sections:?}");
}

/// A file that is in no conflict may hold such lines, for example one about Git.
#[test]
fn start_operation_when_an_ordinary_file_holds_the_same_marks_should_stage_it() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    repository.write("a.txt", "<<<<<<< HEAD\none\n=======\ntwo\n>>>>>>> topic\n").expect("the folder is writable");

    // Act
    let outcome = run(&repository, GitOperation::Stage { paths: paths(&["a.txt"]) });

    // Assert
    assert_eq!(outcome, Some(DONE));
}

/// Covers GITCHANGES-061, also for a rename, whose both names are given, and for what was changed again after staging.
#[test]
fn start_operation_when_unstaging_should_leave_the_files_on_disk_as_they_are() {
    // Arrange
    let repository = repository_with(&["again.txt", "deleted.txt", "old.txt"]).expect("git works");
    repository.write("again.txt", "staged\n").expect("the folder is writable");
    repository.write("new.txt", "new\n").expect("the folder is writable");
    repository.git(["rm", "--quiet", "deleted.txt"]).expect("git works");
    repository.git(["mv", "old.txt", "moved.txt"]).expect("git works");
    repository.git(["add", "--all"]).expect("git works");
    repository.write("again.txt", "changed later\n").expect("the folder is writable");

    // Act
    let outcome = run(&repository, GitOperation::Unstage { paths: paths(&["again.txt", "deleted.txt", "moved.txt", "new.txt", "old.txt"]) });

    // Assert
    let changes = |name, kind| file(name, ChangeSection::Changes, kind);
    assert_eq!(outcome, Some(DONE));
    assert_eq!(
        files_now(&repository),
        Ok(vec![
            changes("again.txt", ChangeKind::Modified),
            changes("deleted.txt", ChangeKind::Deleted),
            changes("moved.txt", ChangeKind::Added),
            changes("new.txt", ChangeKind::Added),
            changes("old.txt", ChangeKind::Deleted),
        ])
    );
    assert_eq!(fs::read_to_string(repository.path("again.txt")).ok().as_deref(), Some("changed later\n"));
    assert!(!repository.path("deleted.txt").exists(), "unstaging does not bring the file back");
}

/// Covers the edge case of a repository without a commit, where there is nothing to go back to.
#[test]
fn start_operation_when_there_is_no_commit_yet_should_stage_unstage_and_make_the_first_one() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("a.txt", "a\n").expect("the folder is writable");
    repository.write("b.txt", "b\n").expect("the folder is writable");

    // Act
    let staged = run(&repository, GitOperation::Stage { paths: paths(&["a.txt", "b.txt"]) });
    let unstaged = run(&repository, GitOperation::Unstage { paths: paths(&["b.txt"]) });
    let after_unstaging = files_now(&repository);
    let committed = run(&repository, commit("first", CommitScope::Staged));

    // Assert
    assert_eq!((staged, unstaged), (Some(DONE), Some(DONE)));
    assert_eq!(after_unstaging, Ok(vec![file("a.txt", ChangeSection::Staged, ChangeKind::Added), file("b.txt", ChangeSection::Changes, ChangeKind::Added)]));
    assert!(matches!(&committed, Some(OperationOutcome::Succeeded { commit: Some(_) })), "{committed:?}");
    assert_eq!(repository.git(["show", "--format=", "--name-only", "HEAD"]).ok().as_deref(), Some("a.txt"));
}

/// Covers GITCHANGES-034 and GITCHANGES-038: exactly what was staged is committed, though the file is different on disk.
#[test]
fn start_operation_when_committing_what_is_staged_should_leave_everything_else() {
    // Arrange
    let repository = repository_with(&["a.txt", "b.txt"]).expect("git works");
    repository.write("a.txt", "staged\n").expect("the folder is writable");
    repository.git(["add", "a.txt"]).expect("git works");
    repository.write("a.txt", "changed later\n").expect("the folder is writable");
    repository.write("b.txt", "changed\n").expect("the folder is writable");

    // Act
    let outcome = run(&repository, commit("the staged part", CommitScope::Staged));

    // Assert
    let short_id = repository.git(["rev-parse", "--short", "HEAD"]).expect("git works");
    assert_eq!(outcome, Some(OperationOutcome::Succeeded { commit: Some(short_id) }));
    assert_eq!(repository.git(["log", "--format=%an <%ae> %s", "-1"]).ok().as_deref(), Some("Ada Example <ada@example.invalid> the staged part"));
    assert_eq!(repository.git(["show", "HEAD:a.txt"]).ok().as_deref(), Some("staged"));
    let changes = |name| file(name, ChangeSection::Changes, ChangeKind::Modified);
    assert_eq!(files_now(&repository), Ok(vec![changes("a.txt"), changes("b.txt")]));
}

/// Covers GITCHANGES-036, with the setting on and off.
#[test]
fn start_operation_when_committing_all_should_take_new_files_only_when_asked_to() {
    // Arrange
    let cases = [(CommitScope::AllChanges, "changed.txt\ndeleted.txt\nnew.txt", 0), (CommitScope::ChangesToKnownFiles, "changed.txt\ndeleted.txt", 1)];

    for (scope, committed, left) in cases {
        let repository = repository_with(&["changed.txt", "deleted.txt"]).expect("git works");
        repository.write("changed.txt", "changed\n").expect("the folder is writable");
        repository.write("new.txt", "new\n").expect("the folder is writable");
        fs::remove_file(repository.path("deleted.txt")).expect("the file is there");

        // Act
        let outcome = run(&repository, commit("all of it", scope));

        // Assert
        assert!(matches!(&outcome, Some(OperationOutcome::Succeeded { commit: Some(_) })), "case: {scope:?}: {outcome:?}");
        assert_eq!(repository.git(["show", "--format=", "--name-only", "HEAD"]).ok().as_deref(), Some(committed), "case: {scope:?}");
        assert_eq!(files_now(&repository).map(|now| now.len()), Ok(left), "case: {scope:?}");
    }
}

/// Covers GITCHANGES-032: the message is committed as it was given, whatever the user's configuration does to messages, and no editor opens for it.
#[test]
fn start_operation_when_the_message_is_unusual_should_commit_it_as_it_is() {
    // Arrange
    let long = format!("subject\n\n{}", "Zeile mit ümlaut 文 ".repeat(5_000).trim_end());
    let cases = ["#12 is fixed\n\n# not a comment\n\n\nafter two empty lines", "--amend", "\"quoted\" $HOME %PATH% 'single' `back`", long.as_str()];

    for message in cases {
        let repository = repository_with(&["a.txt"]).expect("git works");
        repository.git(["config", "commit.cleanup", "strip"]).expect("git works");
        repository.git(["config", "core.editor", "touch ../editor-opened; false"]).expect("git works");
        repository.write("a.txt", "changed\n").expect("the folder is writable");

        // Act
        let outcome = run(&repository, commit(message, CommitScope::AllChanges));

        // Assert
        let case: String = message.chars().take(40).collect();
        assert!(matches!(&outcome, Some(OperationOutcome::Succeeded { commit: Some(_) })), "case: {case}: {outcome:?}");
        assert!(repository.git(["log", "--format=%B", "-1"]).is_ok_and(|committed| committed == message), "case: {case}");
        assert!(!repository.root().join("editor-opened").exists(), "case: {case}");
    }
}

/// Covers GITCHANGES-037, steps 2 and 5: when a hook refuses, nothing is staged that was not staged before, and what the hook wrote is passed on.
#[test]
fn start_operation_when_a_hook_refuses_the_commit_should_leave_everything_as_it_was() {
    // Arrange
    let cases = [("pre-commit", CommitScope::AllChanges), ("commit-msg", CommitScope::ChangesToKnownFiles), ("pre-commit", CommitScope::Staged)];

    for (hook, scope) in cases {
        let repository = repository_with(&["a.txt", "b.txt"]).expect("git works");
        repository.write("a.txt", "changed\n").expect("the folder is writable");
        repository.write("new.txt", "new\n").expect("the folder is writable");
        if scope == CommitScope::Staged {
            repository.git(["add", "a.txt"]).expect("git works");
        }
        write_hook(&repository, hook, "echo the first reason; echo the second reason >&2; exit 1").expect("the folder is writable");
        let before = (files_now(&repository), repository.git(["rev-parse", "HEAD"]).ok());

        // Act
        let outcome = run(&repository, commit("refused", scope));

        // Assert
        let (reason, message) = failure(outcome).expect("the hook refuses");
        assert_eq!(reason, FailureReason::Other, "case: {hook}, {scope:?}");
        for part in ["the first reason", "the second reason"] {
            assert!(message.as_str().contains(part), "case: {hook}, {scope:?}: {}", message.as_str());
        }
        assert_eq!((files_now(&repository), repository.git(["rev-parse", "HEAD"]).ok()), before, "case: {hook}, {scope:?}");
    }
}

/// Covers GITBASE-044: a commit that the user's configuration wants signed is never made without the signature.
#[test]
fn start_operation_when_signing_fails_should_make_no_commit() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    repository.git(["config", "commit.gpgSign", "true"]).expect("git works");
    repository.git(["config", "gpg.program", "this-program-does-not-exist-anywhere"]).expect("git works");
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    let before = (files_now(&repository), repository.git(["rev-parse", "HEAD"]).ok());

    // Act
    let outcome = run(&repository, commit("unsigned", CommitScope::AllChanges));

    // Assert
    let (reason, message) = failure(outcome).expect("the program that signs is missing");
    assert_eq!(reason, FailureReason::Other);
    assert!(message.as_str().contains("this-program-does-not-exist-anywhere"), "{}", message.as_str());
    assert_eq!((files_now(&repository), repository.git(["rev-parse", "HEAD"]).ok()), before);
}

/// Covers GITBASE-044: the line ending rules of the user's Git configuration convert what is committed as they do on the command line.
#[test]
fn start_operation_when_line_endings_are_converted_should_commit_what_git_stores() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    repository.git(["config", "core.autocrlf", "true"]).expect("git works");
    repository.write("a.txt", "first\r\nsecond\r\n").expect("the folder is writable");

    // Act
    let outcome = run(&repository, commit("converted", CommitScope::AllChanges));

    // Assert
    let stored = repository.git(["ls-files", "--eol", "a.txt"]).expect("git works");
    let message = repository.git(["log", "--format=%s", "-1"]).expect("git works");
    assert!(matches!(outcome, Some(OperationOutcome::Succeeded { commit: Some(_) })), "{outcome:?}");
    assert!(stored.contains("i/lf") && stored.contains("w/crlf"), "the index holds LF and the folder CRLF: {stored:?}");
    assert_eq!(message, "converted");
}

/// Covers GITBASE-035. What was staged can be gone when the commit begins, and Git does not call that an error.
#[test]
fn start_operation_when_there_is_nothing_to_commit_should_fail_with_what_git_says() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");

    // Act
    let outcome = run(&repository, commit("nothing", CommitScope::Staged));

    // Assert
    let (reason, message) = failure(outcome).expect("nothing is staged");
    assert_eq!(reason, FailureReason::Other);
    assert!(message.as_str().contains("nothing to commit"), "{}", message.as_str());
}

/// Covers GITBASE-043 and GITBASE-096.
#[test]
fn start_operation_when_git_does_not_know_the_author_should_say_so_until_the_identity_is_set() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    // Without this setting Git makes up an address from the names of the user and the computer, where it can.
    fs::write(repository.user_configuration(), "[user]\n\tuseConfigOnly = true\n").expect("the folder is writable");
    repository.write("a.txt", "changed\n").expect("the folder is writable");

    // Act
    let refused = run(&repository, commit("by nobody", CommitScope::AllChanges));
    let identity = GitOperation::SetIdentity {
        name: "--Grace \"G\" Example".to_owned(),
        email: "grace@example.invalid".to_owned(),
        scope: IdentityScope::AllRepositories,
    };
    let identified = run(&repository, identity);
    let committed = run(&repository, commit("by somebody", CommitScope::AllChanges));

    // Assert
    assert_eq!(failure(refused).map(|(reason, _)| reason), Some(FailureReason::UnknownAuthor));
    assert_eq!(identified, Some(DONE));
    assert!(matches!(&committed, Some(OperationOutcome::Succeeded { commit: Some(_) })), "{committed:?}");
    assert_eq!(repository.git(["log", "--format=%an <%ae>", "-1"]).ok().as_deref(), Some("--Grace \"G\" Example <grace@example.invalid>"));
    assert_eq!(repository.git(["config", "--local", "--get", "user.name"]).ok(), None, "the name is for all repositories");
}

/// Covers GITCONFLICT-025 and GITCONFLICT-026: the commit finishes the merge, also when the result equals the last commit, and other changes stay out.
#[test]
fn start_operation_when_a_merge_is_resolved_should_finish_it_with_the_commit() {
    // Arrange
    for resolution in ["both\n", "main\n"] {
        let repository = repository_with(&["a.txt", "other.txt"]).expect("git works");
        repository.git(["checkout", "--quiet", "-b", "topic"]).expect("git works");
        repository.commit_file("a.txt", "topic\n").expect("git works");
        repository.git(["checkout", "--quiet", "main"]).expect("git works");
        repository.commit_file("a.txt", "main\n").expect("git works");
        repository.git(["merge", "topic"]).expect_err("both changed the line");
        repository.write("a.txt", resolution).expect("the folder is writable");
        repository.git(["add", "a.txt"]).expect("git works");
        repository.write("other.txt", "not part of the merge\n").expect("the folder is writable");

        // Act
        let outcome = run(&repository, commit("merged", CommitScope::Staged));

        // Assert
        let after = snapshot(&repository).expect("the repository can be read");
        assert!(matches!(&outcome, Some(OperationOutcome::Succeeded { commit: Some(_) })), "case: {resolution:?}: {outcome:?}");
        assert_eq!(repository.git(["log", "--format=%P", "-1"]).map(|parents| parents.split(' ').count()).ok(), Some(2), "case: {resolution:?}");
        assert_eq!(after.ongoing_operation, None, "case: {resolution:?}");
        assert_eq!(files(&after), [file("other.txt", ChangeSection::Changes, ChangeKind::Modified)], "case: {resolution:?}");
    }
}

/// Waits until `has_happened` is true, which something written into the folder `signals` next to the repository makes it, and returns whether that was before
/// the operation ended.
///
/// # Errors
///
/// Returns why the folder could not be watched.
fn wait_until(repository: &TestRepository, running: &RunningOperation, has_happened: impl Fn(&Path) -> bool) -> io::Result<bool> {
    let signals = repository.root().join("signals");
    let (mut watch, mut events) = FolderWatch::start().map_err(io::Error::other)?;
    watch.watch(&signals, FolderDepth::FolderOnly).map_err(io::Error::other)?;
    let mut ended = pin!(running.outcome.recv());
    while !has_happened(&signals) {
        let mut event = pin!(events.next());
        let has_ended = gpui::block_on(future::poll_fn(|context| {
            let has_ended = ended.as_mut().poll(context).is_ready();
            if has_ended || event.as_mut().poll(context).is_ready() { Poll::Ready(has_ended) } else { Poll::Pending }
        }));
        if has_ended {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Returns whether [`WAITING_HOOK`] has started.
fn has_hook_started(signals: &Path) -> bool {
    signals.join("started").exists()
}

/// A hook that says that it has started and then waits for the file `go`, or for a minute.
const WAITING_HOOK: &str =
    "touch ../signals/started; count=0; while [ ! -e ../signals/go ] && [ $count -lt 600 ]; do sleep 0.1; count=$((count+1)); done; echo waited";

/// Covers GITBASE-032: a commit is cancelled while a hook runs. No commit is made, nothing new is staged, and no lock stays behind, so Git can go on.
#[test]
fn start_operation_when_a_commit_is_cancelled_should_leave_the_repository_as_it_was() {
    // Arrange
    for scope in [CommitScope::AllChanges, CommitScope::ChangesToKnownFiles, CommitScope::Staged] {
        let repository = repository_with(&["a.txt"]).expect("git works");
        fs::create_dir_all(repository.root().join("signals")).expect("the folder is writable");
        write_hook(&repository, "pre-commit", WAITING_HOOK).expect("the folder is writable");
        repository.write("a.txt", "changed\n").expect("the folder is writable");
        if scope == CommitScope::Staged {
            repository.git(["add", "a.txt"]).expect("git works");
        }
        let before = (files_now(&repository), repository.git(["rev-parse", "HEAD"]).ok());
        let running = repository.program().start_operation(&repository.folder(), commit("cancelled", scope));
        assert!(wait_until(&repository, &running, has_hook_started).expect("the folder can be watched"), "the hook runs");
        let cancel = running.canceller.expect("a commit can be cancelled");

        // Act
        cancel();

        // Assert
        let outcome = running.outcome.recv_blocking().ok();
        assert_eq!(outcome, Some(OperationOutcome::Cancelled), "case: {scope:?}");
        assert_eq!((files_now(&repository), repository.git(["rev-parse", "HEAD"]).ok()), before, "case: {scope:?}");
        repository.git(["add", "--all"]).expect("no lock is left");
        repository.git(["commit", "--quiet", "--no-verify", "--message", "later"]).expect("no lock is left");
    }
}

/// Covers GITBASE-032: what is over in a moment cannot be cancelled.
#[test]
fn start_operation_when_files_are_staged_should_offer_no_way_to_cancel() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    repository.write("a.txt", "changed\n").expect("the folder is writable");

    // Act
    let running = repository.program().start_operation(&repository.folder(), GitOperation::Stage { paths: paths(&["a.txt"]) });

    // Assert
    assert!(running.canceller.is_none());
    assert_eq!(running.outcome.recv_blocking().ok(), Some(DONE));
}

/// Covers GITBASE-095: an operation that nobody follows any more, because Rustide exits, is not ended halfway.
#[test]
fn start_operation_when_nobody_waits_for_it_should_still_finish() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    fs::create_dir_all(repository.root().join("signals")).expect("the folder is writable");
    write_hook(&repository, "pre-commit", WAITING_HOOK).expect("the folder is writable");
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    let before = repository.git(["rev-parse", "HEAD"]).ok();
    let (mut watch, mut events) = FolderWatch::start().expect("folders can be watched");
    watch.watch(&repository.path(".git"), FolderDepth::WithSubfolders).expect("the folder can be watched");
    let running = repository.program().start_operation(&repository.folder(), commit("alone", CommitScope::AllChanges));
    assert!(wait_until(&repository, &running, has_hook_started).expect("the folder can be watched"), "the hook runs");

    // Act
    drop(running);

    // Assert
    fs::write(repository.root().join("signals").join("go"), "").expect("the folder is writable");
    while repository.git(["rev-parse", "HEAD"]).ok() == before {
        gpui::block_on(events.next());
    }
    assert_eq!(repository.git(["log", "--format=%s", "-1"]).ok().as_deref(), Some("alone"));
}

/// Covers GITBASE-037 and GITBASE-095: another program holds the repository only for a moment, so it is tried again. A lock that stays is named and left alone.
#[test]
fn start_operation_when_the_repository_is_locked_should_try_again_and_never_delete_the_lock() {
    // Arrange
    let repository = repository_with(&["a.txt"]).expect("git works");
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    fs::create_dir_all(repository.root().join("signals")).expect("the folder is writable");
    let lock = repository.path(".git/index.lock");
    fs::write(&lock, "").expect("the folder is writable");

    // Act
    let locked = run(&repository, GitOperation::Stage { paths: paths(&["a.txt"]) });
    let is_lock_kept = lock.exists();
    // Git writes what goes wrong into the file that this variable names.
    let program = repository.program().with_variable("GIT_TRACE2", repository.root().join("signals").join("trace"));
    let running = program.start_operation(&repository.folder(), GitOperation::Stage { paths: paths(&["a.txt"]) });
    let has_tried = |signals: &Path| fs::read_to_string(signals.join("trace")).is_ok_and(|trace| trace.contains("index.lock"));
    let was_locked_at_first = wait_until(&repository, &running, has_tried).expect("the folder can be watched");
    fs::remove_file(lock).expect("the lock is there");
    let unlocked = running.outcome.recv_blocking().ok();

    // Assert
    let (reason, message) = failure(locked).expect("the repository is locked");
    assert_eq!(reason, FailureReason::Locked);
    assert!(message.as_str().contains("index.lock"), "{}", message.as_str());
    assert!(is_lock_kept, "the lock belongs to another program");
    assert!(was_locked_at_first, "Git finds the lock");
    assert_eq!(unlocked, Some(DONE));
}

/// Covers GITBASE-004 for operations: they fail like any other when Git cannot be started.
#[test]
fn start_operation_when_git_is_gone_should_fail() {
    // Arrange
    let repository = TestRepository::without_repository().expect("the folder is writable");
    let program = GitProgram::new(repository.root().join("no-git-here"));

    // Act
    let outcome = run_with(&program, &repository, GitOperation::Stage { paths: paths(&["a.txt"]) });

    // Assert
    assert!(failure(outcome).is_some_and(|(_, message)| !message.as_str().is_empty()));
}
