//! Integration tests for [`rustide_git::GitService`]: the commit message, when committing is possible and what is committed (GITCHANGES-030 to GITCHANGES-038,
//! GITCONFLICT-025 and GITCONFLICT-026).

use std::{fs, io, path::Path, time::Duration};

use rustide_commands::CommandOutcome;
use rustide_git::{
    COMMIT_ALL_INCLUDES_NEW_FILES, ChangeKind, ChangeSection, ChangedFile, CommitScope, ConflictKind, FailureReason, GitMessage, GitOperation,
    OngoingOperation, OngoingOperationKind, OperationOutcome, OperationStep, RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_user_interface::SettingsRegistry;
use serde_json::{Value, json};

use crate::git_shell::{GitShell, changed, field, work_folder, work_path};

/// Returns a repository with these files and nothing in progress.
fn snapshot_of(files: Vec<ChangedFile>) -> RepositorySnapshot {
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(files),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns `snapshot` while an operation of `kind` is in progress, with the message that Git prepared for it.
fn during(kind: OngoingOperationKind, snapshot: RepositorySnapshot) -> RepositorySnapshot {
    let step = (kind == OngoingOperationKind::Rebase).then_some(OperationStep { number: 1, count: 2 });
    RepositorySnapshot {
        ongoing_operation: Some(OngoingOperation { kind, step, current: "topic".to_owned(), incoming: "main".to_owned() }),
        prepared_message: Some("Merge branch 'main' into topic".to_owned()),
        ..snapshot
    }
}

/// A file that was changed and not staged.
fn modified() -> ChangedFile {
    changed("a.txt", ChangeSection::Changes, ChangeKind::Modified)
}

/// A file that Git does not know yet.
fn new_file() -> ChangedFile {
    changed("new.txt", ChangeSection::Changes, ChangeKind::Added)
}

/// A file that was changed and staged.
fn staged() -> ChangedFile {
    changed("b.txt", ChangeSection::Staged, ChangeKind::Modified)
}

/// A file in conflict.
fn conflicted() -> ChangedFile {
    changed("clash.txt", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified))
}

/// Returns the shell with `snapshot` read and `message` in the message box.
///
/// # Errors
///
/// Returns why it could not be set up.
fn shell_with(snapshot: &RepositorySnapshot, message: &str) -> Result<GitShell, String> {
    let mut shell = GitShell::with_snapshot(snapshot)?;
    shell.run("git.set-commit-message", &[("text", message)]);
    Ok(shell)
}

/// Returns why a command did not run, or an empty text when it did.
fn refusal(outcome: &CommandOutcome) -> String {
    if let CommandOutcome::Failed { message } = outcome { message.clone() } else { String::new() }
}

/// Returns the text of the message bar, or an empty one when it is closed.
fn bar_text(shell: &GitShell) -> String {
    field(&shell.repository(), "/message/text").and_then(|text| text.as_str().map(str::to_owned)).unwrap_or_default()
}

/// Covers GITCHANGES-034, GITCHANGES-037 and GITBASE-034.
#[test]
fn commit_when_it_succeeds_should_empty_the_message_box_and_name_the_commit() {
    // Arrange
    let clean = snapshot_of(Vec::new());
    let cases = [("git.commit-all", modified(), CommitScope::AllChanges), ("git.commit-staged", staged(), CommitScope::Staged)];

    for (command, file, scope) in cases {
        let mut shell = shell_with(&snapshot_of(vec![file]), "the message").expect("the repository is read");

        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        let operation = shell.next_operation().expect("the commit runs");
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {command}: {outcome:?}");
        assert_eq!(*operation.operation(), GitOperation::Commit { message: "the message".to_owned(), scope }, "case: {command}");
        assert_eq!(shell.commit_message(), "the message", "case: {command}: it stays while the commit runs");
        assert!(operation.end(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }));
        shell.answer_reads(&clean);
        assert_eq!(shell.commit_message(), "", "case: {command}");
        assert_eq!(bar_text(&shell), "Commit 1a2b3c4d was created.", "case: {command}");
        assert_eq!(field(&shell.repository(), "/message/kind"), Some(json!("information")), "case: {command}");
    }
}

/// Covers GITBASE-034: the message of a success closes when the next operation starts.
#[test]
fn commit_when_the_next_operation_starts_should_take_its_message_away() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    shell.run("git.commit-all", &[]);
    shell.end_next_operation(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }, &snapshot).expect("the commit runs");
    let before = bar_text(&shell);

    // Act
    shell.run("git.stage-all", &[]);

    // Assert
    assert_eq!(before, "Commit 1a2b3c4d was created.");
    assert_eq!(field(&shell.repository(), "/message"), Some(Value::Null));
}

/// Covers GITCHANGES-037, step 5, and GITBASE-043: an author who is not known is told how to become known.
#[test]
fn commit_when_it_fails_should_keep_the_message_and_say_why() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let cases =
        [(FailureReason::Other, "the tests do not pass", vec!["the tests do not pass"]), (FailureReason::UnknownAuthor, "fatal: no", vec!["name", "mail"])];

    for (reason, output, expected) in &cases {
        let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
        shell.run("git.commit-all", &[]);

        // Act
        let ended =
            shell.end_next_operation(OperationOutcome::Failed { reason: reason.clone(), message: GitMessage::from_output(output.as_bytes()) }, &snapshot);

        // Assert
        let text = bar_text(&shell);
        assert_eq!(ended, Ok(()));
        assert_eq!(shell.commit_message(), "the message", "case: {reason:?}");
        assert!(expected.iter().all(|part| text.contains(part)), "case: {reason:?}: {text}");
        assert_eq!(field(&shell.repository(), "/message/kind"), Some(json!("warning")), "case: {reason:?}");
    }
}

/// Covers GITBASE-035 and GITBASE-043: the bar's own words for an unknown author are followed by the first line of what Git said, unchanged.
#[test]
fn commit_when_git_does_not_know_the_author_should_end_the_bar_with_the_first_line_git_said() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    shell.run("git.commit-all", &[]);

    // Act
    let ended = shell.end_next_operation(
        OperationOutcome::Failed {
            reason: FailureReason::UnknownAuthor,
            message: GitMessage::from_output(b"Author identity unknown\n\n*** Please tell me who you are.\n"),
        },
        &snapshot,
    );

    // Assert
    let text = bar_text(&shell);
    assert_eq!(ended, Ok(()));
    assert!(text.ends_with("for your commits. Author identity unknown"), "the first line of Git's message follows our words: {text}");
    assert!(!text.contains("Please tell me"), "only the first line: {text}");
}

/// A message that was typed while the commit ran belongs to the next commit.
#[test]
fn commit_when_the_message_was_changed_meanwhile_should_not_throw_the_new_one_away() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    shell.run("git.commit-all", &[]);
    shell.run("git.set-commit-message", &[("text", "the next message")]);

    // Act
    let ended = shell.end_next_operation(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }, &snapshot);

    // Assert
    assert_eq!(ended, Ok(()));
    assert_eq!(shell.commit_message(), "the next message");
}

/// Covers GITCHANGES-032: only spaces at line ends and empty lines around the message go.
#[test]
fn commit_when_the_message_has_spaces_should_remove_those_that_nobody_sees() {
    // Arrange
    let cases = [
        ("subject", "subject"),
        ("\n \n  subject  \t\n\n\n  body\t\n\n \n", "  subject\n\n\n  body"),
        ("#12 is fixed\r\n\r\n# not a comment\r\n", "#12 is fixed\n\n# not a comment"),
    ];

    for (typed, expected) in cases {
        let mut shell = shell_with(&snapshot_of(vec![modified()]), typed).expect("the repository is read");

        // Act
        shell.run("git.commit-all", &[]);

        // Assert
        let operation = shell.next_operation().expect("the commit runs");
        let expected = GitOperation::Commit { message: expected.to_owned(), scope: CommitScope::AllChanges };
        assert_eq!(*operation.operation(), expected, "case: {typed:?}");
    }
}

/// Covers GITCHANGES-035: without a message nothing is committed, though the button is enabled.
#[test]
fn commit_when_the_message_is_empty_should_ask_for_one() {
    // Arrange
    for message in ["", " \n\t\r\n "] {
        let mut shell = shell_with(&snapshot_of(vec![modified()]), message).expect("the repository is read");
        let is_enabled = shell.is_enabled("git.commit-all");

        // Act
        let outcome = shell.run("git.commit-all", &[]);

        // Assert
        assert!(is_enabled, "case: {message:?}");
        assert_eq!(refusal(&outcome), "Type a message for the commit first.", "case: {message:?}");
        assert_eq!(bar_text(&shell), "Type a message for the commit first.", "case: {message:?}");
        assert!(shell.next_operation().is_none(), "case: {message:?}");
    }
}

/// Covers GITCHANGES-034, GITCHANGES-035, GITCHANGES-036, GITCONFLICT-001, GITCONFLICT-003 and GITCONFLICT-025: which of the two commands can run.
#[test]
fn commit_commands_when_the_state_changes_should_be_enabled_as_there_is_something_to_commit() {
    // Arrange
    let merge = |files| during(OngoingOperationKind::Merge, snapshot_of(files));
    let rebase = |files| during(OngoingOperationKind::Rebase, snapshot_of(files));
    let cases = [
        ("nothing changed", snapshot_of(Vec::new()), [false, false]),
        ("a change", snapshot_of(vec![modified()]), [true, false]),
        ("a new file", snapshot_of(vec![new_file()]), [true, false]),
        ("something is staged", snapshot_of(vec![modified(), staged()]), [false, true]),
        ("a conflict without a merge, as after applying a stash", snapshot_of(vec![modified(), conflicted()]), [false, false]),
        ("a merge with conflicts", merge(vec![staged(), conflicted()]), [false, false]),
        ("a merge that is resolved", merge(vec![staged()]), [false, true]),
        ("a merge whose result equals the last commit", merge(Vec::new()), [false, true]),
        ("a merge with other changes", merge(vec![modified()]), [false, true]),
        ("a rebase", rebase(vec![staged()]), [false, false]),
        ("a rebase with changes", rebase(vec![modified()]), [false, false]),
    ];

    for (case, snapshot, expected) in cases {
        let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");

        // Act
        let is_enabled = ["git.commit-all", "git.commit-staged"].map(|command| shell.is_enabled(command));

        // Assert
        assert_eq!(is_enabled, expected, "case: {case}");
        for (command, _) in ["git.commit-all", "git.commit-staged"].into_iter().zip(expected).filter(|(_, can_run)| !can_run) {
            let reason = refusal(&shell.run(command, &[]));
            assert!(!reason.is_empty(), "case: {case}, {command}");
            assert!(!case.starts_with("a rebase") || reason.contains("Continue or abort"), "case: {case}, {command}: {reason}");
            assert!(shell.next_operation().is_none(), "case: {case}, {command}");
        }
    }
}

/// Covers GITCHANGES-036: the setting, with both of its values and a change while Rustide runs.
#[test]
fn commit_all_when_new_files_are_left_out_should_need_another_change() {
    // Arrange
    let mut shell = shell_with(&snapshot_of(vec![modified(), new_file()]), "the message").expect("the repository is read");
    let registered = shell.context.read(SettingsRegistry::settings).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    let default = shell.context.read(|app| SettingsRegistry::get(app, &COMMIT_ALL_INCLUDES_NEW_FILES));

    // Act
    shell.context.update(|app| SettingsRegistry::set(app, &COMMIT_ALL_INCLUDES_NEW_FILES, false));

    // Assert
    shell.run("git.commit-all", &[]);
    let operation = shell.next_operation().expect("the commit runs");
    assert!(registered.contains(&"git.commit-all-includes-new-files"), "settings: {registered:?}");
    assert!(default);
    assert!(matches!(operation.operation(), GitOperation::Commit { scope: CommitScope::ChangesToKnownFiles, .. }), "{operation:?}");
    assert!(operation.end(OperationOutcome::Cancelled));
    shell.answer_reads(&snapshot_of(vec![new_file()]));
    let reason = refusal(&shell.run("git.commit-all", &[]));
    assert!(!shell.is_enabled("git.commit-all"));
    assert!(reason.contains("new files") && reason.contains("staged"), "{reason}");
    assert!(shell.next_operation().is_none());
    shell.context.update(|app| SettingsRegistry::set(app, &COMMIT_ALL_INCLUDES_NEW_FILES, true));
    assert!(shell.is_enabled("git.commit-all"));
}

/// Covers GITCONFLICT-025: Git's message for the merge fills an empty box, and never replaces what the user wrote.
#[test]
fn commit_message_when_a_merge_begins_should_take_the_prepared_one_only_into_an_empty_box() {
    // Arrange
    let before = snapshot_of(Vec::new());
    let merging = during(OngoingOperationKind::Merge, snapshot_of(vec![staged()]));
    let cases = [("", "Merge branch 'main' into topic"), ("mine", "mine")];

    for (typed, expected) in cases {
        let mut shell = shell_with(&before, typed).expect("the repository is read");
        shell.refresh();

        // Act
        shell.answer_reads(&merging);

        // Assert
        assert_eq!(shell.commit_message(), expected, "case: {typed:?}");
    }
}

/// Covers GITCONFLICT-025: the user can empty the box, and the next read does not fill it again.
#[test]
fn commit_message_when_the_prepared_one_was_deleted_should_stay_empty() {
    // Arrange
    let merging = during(OngoingOperationKind::Merge, snapshot_of(vec![staged()]));
    let later = during(OngoingOperationKind::Merge, snapshot_of(vec![staged(), modified()]));
    let mut shell = shell_with(&merging, "").expect("the repository is read");

    // Act
    shell.refresh();
    shell.answer_reads(&later);

    // Assert
    assert_eq!(shell.commit_message(), "");
}

/// Covers GITCONFLICT-026: after finishing a merge the message bar says that there are changes left.
#[test]
fn commit_staged_when_a_merge_leaves_changes_out_should_say_so() {
    // Arrange
    let cases = [(Vec::new(), true), (vec![modified()], false)];

    for (left, is_plain) in cases {
        let mut shell = shell_with(&during(OngoingOperationKind::Merge, snapshot_of(vec![staged()])), "merged").expect("the repository is read");
        shell.run("git.commit-staged", &[]);

        // Act
        let ended = shell.end_next_operation(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }, &snapshot_of(left));

        // Assert
        let text = bar_text(&shell);
        assert_eq!(ended, Ok(()));
        assert!(text.starts_with("Commit 1a2b3c4d was created."), "{text}");
        assert_eq!(text.len() == "Commit 1a2b3c4d was created.".len(), is_plain, "{text}");
    }
}

/// Covers GITCHANGES-031: each repository keeps its unfinished message while Rustide runs.
#[test]
fn commit_message_when_another_repository_is_opened_should_belong_to_its_own() {
    // Arrange
    let first = snapshot_of(vec![modified()]);
    let second = RepositorySnapshot { top_folder: work_path("../Another"), ..first.clone() };
    let mut shell = shell_with(&first, "about the first").expect("the repository is read");

    // Act
    shell.open_solution(&second.top_folder);
    shell.answer_next(RepositoryReading::Ready(Box::new(second))).expect("the repository is read");
    let in_second = shell.commit_message();
    shell.open_solution(&first.top_folder);
    shell.answer_next(RepositoryReading::Ready(Box::new(first))).expect("the repository is read");

    // Assert
    assert_eq!(in_second, "");
    assert_eq!(shell.commit_message(), "about the first");
}

/// Starts Rustide with the folder `kept`, where unfinished messages are, and opens the repository of `snapshot`.
///
/// # Errors
///
/// Returns why it could not be set up.
fn started_with(kept: &Path, snapshot: &RepositorySnapshot) -> Result<GitShell, String> {
    let mut shell = GitShell::with_message_folder(Some(kept)).map_err(|error| error.to_string())?;
    shell.open_solution(&snapshot.top_folder);
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot.clone())))?;
    Ok(shell)
}

/// Returns whether a file in the folder `kept` holds `text`.
///
/// # Errors
///
/// Returns why the folder could not be read.
fn is_kept(kept: &Path, text: &str) -> io::Result<bool> {
    for entry in fs::read_dir(kept)? {
        if String::from_utf8_lossy(&fs::read(entry?.path())?).contains(text) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Covers GITCHANGES-031: each repository keeps its unfinished message over a restart, until it is committed, and nothing is left of it then.
#[test]
fn commit_message_when_rustide_is_started_again_should_still_be_there() {
    // Arrange
    let kept = tempfile::tempdir().expect("the folder is writable");
    let first = snapshot_of(vec![modified()]);
    let second = RepositorySnapshot { top_folder: work_path("../Another"), ..first.clone() };
    let typed = "subject \n\nbody: ümlaut, \"quoted\"\n#12";
    let mut shell = started_with(kept.path(), &first).expect("the repository is read");
    shell.run("git.set-commit-message", &[("text", typed)]);
    shell.pass(Duration::from_secs(1));
    drop(shell);

    // Act
    let in_second = started_with(kept.path(), &second).expect("the repository is read").commit_message();
    let mut second_run = started_with(kept.path(), &first).expect("the repository is read");
    let in_first = second_run.commit_message();
    let is_kept_before = is_kept(kept.path(), "ümlaut");
    second_run.run("git.commit-all", &[]);
    second_run.end_next_operation(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }, &first).expect("the commit runs");
    second_run.pass(Duration::from_secs(1));
    drop(second_run);
    let after_committing = started_with(kept.path(), &first).expect("the repository is read").commit_message();

    // Assert
    assert_eq!((in_second.as_str(), in_first.as_str(), after_committing.as_str()), ("", typed, ""));
    assert!(is_kept_before.expect("the folder is there"), "the message is in the folder");
    assert!(!is_kept(kept.path(), "ümlaut").expect("the folder is there"), "the message is deleted with the commit");
}

/// What is kept can be damaged, for example by a full disk. Then the message is lost and everything else works, also keeping the next one.
#[test]
fn commit_message_when_what_was_kept_is_damaged_should_be_empty() {
    // Arrange
    let kept = tempfile::tempdir().expect("the folder is writable");
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = started_with(kept.path(), &snapshot).expect("the repository is read");
    shell.run("git.set-commit-message", &[("text", "lost")]);
    shell.pass(Duration::from_secs(1));
    drop(shell);
    let files: Vec<_> = fs::read_dir(kept.path()).expect("the folder is there").filter_map(Result::ok).map(|entry| entry.path()).collect();
    for file in &files {
        fs::write(file, b"\xff\x00{").expect("the file is writable");
    }

    // Act
    let mut second_run = started_with(kept.path(), &snapshot).expect("the repository is read");

    // Assert
    let damaged = second_run.commit_message();
    second_run.run("git.set-commit-message", &[("text", "the next one")]);
    second_run.pass(Duration::from_secs(1));
    drop(second_run);
    assert!(!files.is_empty(), "the message is kept in the folder");
    assert_eq!(damaged, "");
    assert_eq!(started_with(kept.path(), &snapshot).expect("the repository is read").commit_message(), "the next one");
}

/// Covers GITBASE-015 and AGENTS.md rule 25: the result of an operation that ran in a repository that is no longer shown is dropped and does not appear in
/// the message bar of the repository opened meanwhile.
#[test]
fn commit_when_it_ends_after_another_solution_was_opened_should_leave_the_new_one_alone() {
    // Arrange
    let other = RepositorySnapshot { top_folder: work_folder().join("Other"), ..snapshot_of(vec![modified()]) };
    let mut shell = shell_with(&snapshot_of(vec![modified()]), "Fix").expect("the repository is read");
    let outcome = shell.run("git.commit-all", &[]);
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "the commit starts: {outcome:?}");
    let commit = shell.next_operation().expect("the commit runs");
    shell.close_solution();
    shell.open_solution(&other.top_folder);
    shell.answer_next(RepositoryReading::Ready(Box::new(other.clone()))).expect("the other repository is read");

    // Act
    assert!(commit.end(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }));
    let _answered = shell.answer_reads(&other);

    // Assert
    assert_eq!(field(&shell.repository(), "/message"), Some(Value::Null), "no result of the repository that was closed before");
}
