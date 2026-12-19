//! Integration tests for what Git finishes before Rustide ends (GITBASE-095, EXITING-011, EXITING-013).

use std::{path::Path, time::Duration};

use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_git::{
    ChangeKind, ChangeSection, OperationOutcome, RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_user_interface::{ANSWER_QUESTION, CommandDispatcher, ExitProgress, StateRegistry, exit_progress, exit_rustide, exit_works};

use crate::git_shell::{GitShell, changed, work_folder, work_path};

/// An operation that went well.
const DONE: OperationOutcome = OperationOutcome::Succeeded { commit: None };

/// Returns a repository with the one changed file `a.txt`.
fn simple_snapshot() -> RepositorySnapshot {
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![changed("a.txt", ChangeSection::Changes, ChangeKind::Modified)]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Exits Rustide and lets what that starts settle. No time passes.
fn exit(shell: &GitShell) {
    shell.context.update(exit_rustide);
    shell.context.run_until_parked();
}

/// Returns how far exiting is.
fn progress(shell: &GitShell) -> ExitProgress {
    shell.context.read(exit_progress)
}

/// Covers EXITING-004 and GITBASE-095: a read is ended, and there is nothing else to wait for.
#[test]
fn exit_rustide_when_the_repository_is_being_read_should_end_without_a_pause() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(Path::new("/work/Shop"));
    let read = shell.next_read().expect("a read was started");
    let works = shell.context.read(exit_works);

    // Act
    exit(&shell);

    // Assert
    assert_eq!(progress(&shell), ExitProgress::Ended);
    assert!(read.is_unwanted());
    assert!(works.contains(&("Git", Duration::from_secs(10))), "{works:?}");
}

/// Covers EXITING-011: the operation is waited for although nothing else holds the service any more, as it is when the windows have closed.
#[test]
fn exit_rustide_when_an_operation_runs_should_end_after_it() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.run("git.stage-all", &[]);
    let operation = shell.next_operation().expect("the operation runs");

    // Act
    shell.context.update(exit_rustide);
    drop(shell.service.take());
    shell.context.run_until_parked();
    let while_running = progress(&shell);
    let was_waited_for = operation.end(DONE);
    while let Some(read) = shell.next_read() {
        read.answer(RepositoryReading::Ready(Box::new(snapshot.clone())));
    }
    shell.context.run_until_parked();

    // Assert
    assert_eq!((while_running, was_waited_for), (ExitProgress::Finishing, true));
    assert_eq!(progress(&shell), ExitProgress::Ended);
}

/// Covers EXITING-011 and EXITING-013: an operation that takes too long is left to finish by itself, and the message that was just typed is kept all the same.
#[test]
fn exit_rustide_when_an_operation_takes_too_long_should_leave_it_and_have_kept_the_message() {
    // Arrange
    let kept = tempfile::tempdir().expect("the folder is writable");
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_message_folder(Some(kept.path())).expect("the service can be created");
    shell.open_solution(&work_folder());
    shell.answer_reads(&snapshot);
    shell.run("git.stage-all", &[]);
    let operation = shell.next_operation().expect("the operation runs");
    shell.run("git.set-commit-message", &[("text", "unfinished")]);

    // Act
    exit(&shell);
    let kept_at_once = kept.path().read_dir().expect("the folder is there").count();
    shell.pass(Duration::from_millis(9_900));
    let before_the_limit = progress(&shell);
    shell.pass(Duration::from_millis(100));

    // Assert
    assert_eq!((before_the_limit, progress(&shell)), (ExitProgress::Finishing, ExitProgress::Ended));
    assert!(!operation.is_cancelled(), "it goes on by itself");
    assert_eq!(kept_at_once, 1, "the message does not wait for the operation");
}

/// Covers the edge case of work in several steps: what the user wanted, and answered the question for, is done although Rustide exits while the document is
/// still being saved.
#[test]
fn exit_rustide_when_a_document_is_saved_for_an_operation_should_wait_for_the_operation_too() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let document = shell.open_document(&work_path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    let asked = shell.run("git.stage-all", &[]);
    let question = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let answer = CommandArguments::default().with("question", question["id"].to_string()).with("answer", "save");

    // Act
    shell.context.update(|app| {
        CommandDispatcher::run(ANSWER_QUESTION, &answer, app);
        exit_rustide(app);
    });
    shell.context.run_until_parked();
    let while_running = progress(&shell);
    let ended = shell.end_next_operation(DONE, &snapshot);
    shell.context.run_until_parked();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!((while_running, ended), (ExitProgress::Finishing, Ok(())));
    assert_eq!(progress(&shell), ExitProgress::Ended);
}
