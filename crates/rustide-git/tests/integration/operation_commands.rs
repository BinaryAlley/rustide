//! Integration tests for [`rustide_git::GitService`]: the commands that stage and unstage, and how operations run, wait, end and show (GITBASE-030 to
//! GITBASE-037 and GITBASE-080 to GITBASE-096).

use std::{path::Path, time::Duration};

use rustide_commands::{AgentAccess, CommandId, CommandOutcome, PermissionNeed};
use rustide_git::{
    COMMIT, ChangeKind, ChangeSection, ChangedFile, ConflictKind, FailureReason, GitMessage, GitOperation, GitService, OperationOutcome, RepositoryPath,
    RepositoryReading, RepositorySnapshot,
    fixtures::{FakeOperation, RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, StatusMessage};
use serde_json::{Value, json};

use crate::git_shell::{GitShell, PAUSE, changed, field, work_folder, work_path};

/// The outcome of an operation that makes no commit.
const DONE: OperationOutcome = OperationOutcome::Succeeded { commit: None };

/// Returns a repository with files in all sections: one is staged and changed again, one is renamed, and one is in conflict.
fn sample_snapshot() -> RepositorySnapshot {
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![
            changed("clash.txt", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified)),
            changed("src/a.txt", ChangeSection::Staged, ChangeKind::Modified),
            changed("src/a.txt", ChangeSection::Changes, ChangeKind::Modified),
            changed("src/deep/b.txt", ChangeSection::Changes, ChangeKind::Deleted),
            ChangedFile {
                old_path: Some(RepositoryPath::from_bytes(b"old.txt".to_vec())),
                ..changed("src/renamed.txt", ChangeSection::Staged, ChangeKind::Renamed)
            },
            changed("srcs.txt", ChangeSection::Changes, ChangeKind::Added),
        ]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns a repository with the one changed file `a.txt`.
fn simple_snapshot() -> RepositorySnapshot {
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![changed("a.txt", ChangeSection::Changes, ChangeKind::Modified)]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns the path of `name` in the sample repository as a command takes it.
fn path(name: &str) -> String {
    work_path(name).to_string_lossy().into_owned()
}

/// Returns what `operation` does: its kind and the names of the files.
fn described(operation: &FakeOperation) -> (&'static str, Vec<String>) {
    let names = |paths: &[RepositoryPath]| {
        let mut names: Vec<String> = paths.iter().map(RepositoryPath::to_text).collect();
        names.sort();
        names
    };
    match operation.operation() {
        GitOperation::Stage { paths } => ("stage", names(paths)),
        GitOperation::Unstage { paths } => ("unstage", names(paths)),
        GitOperation::StagePart { .. } => ("stage-part", Vec::new()),
        GitOperation::UnstagePart { .. } => ("unstage-part", Vec::new()),
        GitOperation::Commit { .. } => ("commit", Vec::new()),
        GitOperation::Amend { .. } => ("amend", Vec::new()),
        GitOperation::SetIdentity { name, email, .. } => ("set-identity", vec![name.clone(), email.clone()]),
        GitOperation::UndoChanges { restore, delete } => ("undo-changes", names(restore).into_iter().chain(names(delete)).collect()),
        GitOperation::Ignore { .. } => ("ignore", Vec::new()),
        GitOperation::DeleteFile { .. } => ("delete-file", Vec::new()),
        GitOperation::Stash { .. } => ("stash", Vec::new()),
        GitOperation::ApplyStash { .. } => ("apply-stash", Vec::new()),
        GitOperation::PopStash { .. } => ("pop-stash", Vec::new()),
        GitOperation::DropStash { .. } => ("drop-stash", Vec::new()),
        GitOperation::DropAllStashes => ("drop-all-stashes", Vec::new()),
        GitOperation::RestoreStash { .. } => ("restore-stash", Vec::new()),
        GitOperation::Merge { .. } => ("merge", Vec::new()),
        GitOperation::Rebase { .. } => ("rebase", Vec::new()),
        GitOperation::SwitchWithStash { .. } | GitOperation::CheckoutRemoteWithStash { .. } => ("switch-with-stash", Vec::new()),
        GitOperation::CheckoutBranch { .. }
        | GitOperation::CheckoutRemoteBranch { .. }
        | GitOperation::CreateBranch { .. }
        | GitOperation::RenameBranch { .. }
        | GitOperation::DeleteBranch { .. }
        | GitOperation::RestoreBranch { .. } => ("branch", Vec::new()),
        GitOperation::Fetch { .. } => ("fetch", Vec::new()),
        GitOperation::Pull { .. } => ("pull", Vec::new()),
        GitOperation::Push { .. } => ("push", Vec::new()),
        GitOperation::PushTags { .. } => ("push-tags", Vec::new()),
        GitOperation::ForcePush { .. } => ("force-push", Vec::new()),
        GitOperation::Sync { .. } => ("sync", Vec::new()),
        GitOperation::CommitAndPush { .. } => ("commit-and-push", Vec::new()),
        GitOperation::CommitAndSync { .. } => ("commit-and-sync", Vec::new()),
        GitOperation::AbortOperation { .. } => ("abort-operation", Vec::new()),
        GitOperation::ContinueOperation { .. } => ("continue-operation", Vec::new()),
        GitOperation::SkipCommit { .. } => ("skip-commit", Vec::new()),
        GitOperation::ResolveConflict { .. } => ("resolve-conflict", Vec::new()),
        GitOperation::AcceptMerge { .. } => ("accept-merge", Vec::new()),
        GitOperation::AddRemote { .. } => ("add-remote", Vec::new()),
        GitOperation::EditRemote { .. } => ("edit-remote", Vec::new()),
        GitOperation::RemoveRemote { .. } => ("remove-remote", Vec::new()),
        GitOperation::DeleteRemoteBranch { .. } => ("delete-remote-branch", Vec::new()),
        GitOperation::CheckoutCommit { commit } => ("checkout-commit", vec![commit.clone()]),
        GitOperation::RevertCommit { commit } => ("revert-commit", vec![commit.clone()]),
        GitOperation::ResetBranch { commit, mode } => ("reset-branch", vec![commit.clone(), format!("{mode:?}")]),
        GitOperation::CherryPickCommit { commit } => ("cherry-pick", vec![commit.clone()]),
        GitOperation::SquashCommits { commits, .. } => ("squash", commits.clone()),
        GitOperation::NewTag { tag, .. } => ("new-tag", vec![tag.clone()]),
        GitOperation::DeleteTag { tag } => ("delete-tag", vec![tag.clone()]),
        GitOperation::PushTag { tag } => ("push-tag", vec![tag.clone()]),
        GitOperation::UnsetUpstream { branch } => ("unset-upstream", vec![branch.clone()]),
        GitOperation::AmendMessage { commit, .. } => ("amend-message", vec![commit.clone()]),
        GitOperation::UndoBranchChange { commit } => ("undo-branch-change", vec![commit.clone()]),
    }
}

/// Returns the number of the operation that was started.
fn number(outcome: &CommandOutcome) -> Option<u64> {
    if let CommandOutcome::Started { operation } = outcome { Some(*operation) } else { None }
}

/// Returns why a command did not run, or an empty text when it did.
fn refusal(outcome: &CommandOutcome) -> String {
    if let CommandOutcome::Failed { message } = outcome { message.clone() } else { String::new() }
}

/// Returns the failure that Git describes with `text`.
fn failed(text: &str) -> OperationOutcome {
    OperationOutcome::Failed { reason: FailureReason::Other, message: GitMessage::from_output(text.as_bytes()) }
}

/// Returns the result of the operation `number`, such as `running`.
fn result(shell: &GitShell, number: Option<u64>) -> Option<Value> {
    shell.operation(number?).and_then(|operation| operation.get("result").cloned())
}

/// Covers GITCHANGES-040, GITCHANGES-060, GITCHANGES-061, GITBASE-090 and GITBASE-093: which files each command is about.
#[test]
fn stage_and_unstage_when_given_a_path_should_take_the_files_of_the_section_under_it() {
    // Arrange
    let quoted = {
        let mut bytes = work_folder().to_string_lossy().into_owned().into_bytes();
        bytes.extend_from_slice(b"/caf\xe9.txt");
        RepositoryPath::from_bytes(bytes).to_text()
    };
    let mut snapshot = sample_snapshot();
    snapshot.files.push(ChangedFile { path: RepositoryPath::from_bytes(b"caf\xe9.txt".to_vec()), ..changed("", ChangeSection::Changes, ChangeKind::Added) });
    let cases = [
        ("git.stage", Some(path("src/a.txt")), "stage", vec!["src/a.txt"]),
        ("git.stage", Some(path("src")), "stage", vec!["src/a.txt", "src/deep/b.txt"]),
        ("git.stage", Some(path("clash.txt")), "stage", vec!["clash.txt"]),
        ("git.stage", Some(quoted), "stage", vec!["\"caf\\351.txt\""]),
        ("git.stage", Some(work_folder().to_string_lossy().into_owned()), "stage", vec!["\"caf\\351.txt\"", "src/a.txt", "src/deep/b.txt", "srcs.txt"]),
        ("git.stage-all", None, "stage", vec!["\"caf\\351.txt\"", "src/a.txt", "src/deep/b.txt", "srcs.txt"]),
        ("git.unstage", Some(path("src/a.txt")), "unstage", vec!["src/a.txt"]),
        ("git.unstage", Some(path("src/renamed.txt")), "unstage", vec!["old.txt", "src/renamed.txt"]),
        ("git.unstage", Some(path("src")), "unstage", vec!["old.txt", "src/a.txt", "src/renamed.txt"]),
        ("git.unstage-all", None, "unstage", vec!["old.txt", "src/a.txt", "src/renamed.txt"]),
    ];

    for (command, argument, kind, names) in cases {
        let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
        let arguments: Vec<(&str, &str)> = argument.iter().map(|given| ("path", given.as_str())).collect();

        // Act
        let outcome = shell.run(command, &arguments);

        // Assert
        let operation = shell.next_operation();
        assert!(number(&outcome).is_some(), "case: {command} {argument:?}: {outcome:?}");
        assert_eq!(operation.as_ref().map(described), Some((kind, names.into_iter().map(str::to_owned).collect())), "case: {command} {argument:?}");
        assert_eq!(operation.as_ref().map(FakeOperation::top_folder), Some(work_folder().as_path()), "case: {command} {argument:?}");
    }
}

/// Covers GITBASE-093, AGENTS.md rule 30, and paths that only look as if they were in the repository.
#[test]
fn stage_and_unstage_when_there_is_nothing_at_the_path_should_refuse_and_start_nothing() {
    // Arrange
    let outside = ["src", "..", "..", "Other", "a.txt"].iter().fold(work_folder(), |folder, part| folder.join(part)).to_string_lossy().into_owned();
    let cases = [
        ("a relative path", "git.stage", "src/a.txt".to_owned(), "absolute"),
        ("a relative path", "git.unstage", "src/a.txt".to_owned(), "absolute"),
        ("an empty path", "git.stage", String::new(), "absolute"),
        ("a path that leaves the repository", "git.stage", outside, ""),
        ("another folder with a similar name", "git.stage", path("../Shops"), ""),
        ("a file that did not change", "git.stage", path("src/unchanged.txt"), ""),
        ("a file that is staged only", "git.stage", path("src/renamed.txt"), ""),
        ("a file that is not staged", "git.unstage", path("srcs.txt"), ""),
        ("the beginning of a name", "git.stage", path("src/deep/b"), ""),
        ("a quoted name that is cut off", "git.stage", "\"caf\\35".to_owned(), ""),
    ];

    for (case, command, argument, hint) in cases {
        let mut shell = GitShell::with_snapshot(&sample_snapshot()).expect("the repository is read");

        // Act
        let outcome = shell.run(command, &[("path", &argument)]);

        // Assert
        let message = refusal(&outcome);
        assert!(!message.is_empty() && message.contains(hint), "case: {case}: {outcome:?}");
        assert!(shell.next_operation().is_none(), "case: {case}");
        assert_eq!(field(&shell.repository(), "/operations"), Some(json!([])), "case: {case}");
    }
}

/// Covers GITBASE-082 and GITBASE-083: an agent that sees "succeeded" sees the new state as well, though an older read ended in between.
#[test]
fn stage_when_the_operation_has_ended_should_succeed_only_with_the_state_read_after_it() {
    // Arrange
    let (before, mut after) = (simple_snapshot(), simple_snapshot());
    after.files = vec![changed("a.txt", ChangeSection::Staged, ChangeKind::Modified)];
    let mut shell = GitShell::with_snapshot(&before).expect("the repository is read");
    shell.refresh();
    let older_read = shell.next_read().expect("a read was started");

    // Act
    let outcome = shell.run("git.stage", &[("path", &path("a.txt"))]);

    // Assert
    let number = number(&outcome);
    let running = shell.repository();
    assert_eq!(result(&shell, number), Some(json!("running")));
    assert_eq!(field(&running, "/runningOperation/number"), number.map(|number| json!(number)));
    assert_eq!(field(&running, "/runningOperation/kind"), Some(json!("stage")));
    assert_eq!(field(&running, "/runningOperation/canCancel"), Some(json!(false)));
    assert_eq!(field(&running, "/runningOperation/progress"), Some(Value::Null), "Git reports no progress for staging");
    assert!(shell.next_operation().expect("the operation runs").end(DONE));
    let _is_wanted = older_read.answer(RepositoryReading::Ready(Box::new(before)));
    shell.context.run_until_parked();
    assert_eq!(result(&shell, number), Some(json!("running")), "the state is older than the operation's end");
    shell.answer_next(RepositoryReading::Ready(Box::new(after))).expect("the state is read at once after the operation");
    assert_eq!(result(&shell, number), Some(json!("succeeded")));
    assert_eq!(field(&shell.repository(), "/runningOperation"), Some(Value::Null));
    assert_eq!(field(&shell.repository(), "/fileCounts/staged"), Some(json!(1)));
}

/// Covers GITBASE-034, GITBASE-035, GITBASE-036 and GITBASE-094.
#[test]
fn stage_when_the_operation_fails_should_say_why_and_read_the_state_again() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let output = format!("{}\nfatal: cannot reach https://ada:s3cret@example.invalid/shop", "noise ".repeat(GitMessage::MAXIMUM_LENGTH));
    let number = number(&shell.run("git.stage-all", &[]));

    // Act
    let ended = shell.end_next_operation(failed(&output), &snapshot);

    // Assert
    let state = shell.repository();
    let text = field(&state, "/message/text").and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default();
    let details = field(&state, "/message/details").and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default();
    assert_eq!(ended, Ok(()), "the state is read after a failure too");
    assert_eq!(result(&shell, number), Some(json!("failed")));
    assert_eq!(field(&state, "/message/kind"), Some(json!("warning")));
    assert_eq!(field(&state, "/message/isShortened"), Some(json!(true)));
    assert!(text.contains("cannot reach https://***@example.invalid/shop") && !text.contains("noise"), "the line with the reason: {text}");
    assert!(details.contains("noise") && details.len() <= GitMessage::MAXIMUM_LENGTH, "length: {}", details.len());
    assert!(shell.operation(number.unwrap_or_default()).is_some_and(|operation| operation.get("problem") == Some(&json!(text))), "state: {text}");
    assert!(!state.to_string().contains("s3cret"));
}

/// An operation whose end is never heard of, for example because a thread could not be started, must not block all others for ever.
#[test]
fn stage_when_the_operation_breaks_off_should_count_as_failed() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let number = number(&shell.run("git.stage-all", &[]));

    // Act
    drop(shell.next_operation().expect("the operation runs"));

    // Assert
    shell.answer_reads(&snapshot);
    assert_eq!(result(&shell, number), Some(json!("failed")));
    assert!(shell.is_enabled("git.stage-all"));
}

/// Covers GITBASE-030: staging and unstaging wait for each other in order, and none is lost.
#[test]
fn stage_when_another_one_runs_should_wait_for_its_turn() {
    // Arrange
    let snapshot = sample_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

    // Act
    let outcomes = [
        shell.run("git.stage", &[("path", &path("srcs.txt"))]),
        shell.run("git.unstage", &[("path", &path("src/renamed.txt"))]),
        shell.run("git.stage", &[("path", &path("src/deep"))]),
    ];

    // Assert
    let numbers = outcomes.each_ref().map(number);
    assert!(numbers.iter().all(Option::is_some) && numbers.is_sorted_by(|earlier, later| earlier < later), "{outcomes:?}");
    let mut order = Vec::new();
    for _ in 0..numbers.len() {
        let operation = shell.next_operation().expect("the next one runs");
        assert!(shell.next_operation().is_none(), "two operations run at the same time");
        order.push(described(&operation));
        assert!(operation.end(DONE));
        shell.answer_reads(&snapshot);
    }
    let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    assert_eq!(order, [("stage", names(&["srcs.txt"])), ("unstage", names(&["old.txt", "src/renamed.txt"])), ("stage", names(&["src/deep/b.txt"]))]);
    assert!(numbers.iter().all(|number| result(&shell, *number) == Some(json!("succeeded"))), "state: {}", shell.repository());
}

/// Covers GITBASE-030: while a commit runs, everything else is disabled and says what is running.
#[test]
fn stage_when_a_commit_runs_should_be_refused_with_its_name() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.run("git.set-commit-message", &[("text", "message")]);
    shell.run("git.commit-all", &[]);

    for (command, arguments) in [("git.stage", vec![("path", path("a.txt"))]), ("git.stage-all", Vec::new()), ("git.commit-all", Vec::new())] {
        let given: Vec<(&str, &str)> = arguments.iter().map(|(name, value)| (*name, value.as_str())).collect();

        // Act
        let outcome = shell.run(command, &given);

        // Assert
        assert!(refusal(&outcome).to_lowercase().contains("commit"), "case: {command}: {outcome:?}");
        assert!(!shell.is_enabled(command), "case: {command}");
    }
    assert!(shell.next_operation().is_some_and(|operation| described(&operation).0 == "commit"));
    assert!(shell.next_operation().is_none(), "nothing else was started");
}

/// Covers GITBASE-030: only staging and unstaging wait for each other.
#[test]
fn commit_when_staging_runs_should_be_refused_with_its_name() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.run("git.set-commit-message", &[("text", "message")]);
    shell.run("git.stage-all", &[]);
    let staging = shell.next_operation().expect("staging runs");

    // Act
    let outcomes = [shell.run("git.commit-all", &[]), shell.run("git.set-identity", &[("name", "Ada Example"), ("email", "ada@example.invalid")])];

    // Assert
    assert!(outcomes.iter().all(|outcome| refusal(outcome).to_lowercase().contains("stag")), "{outcomes:?}");
    assert!(!shell.is_enabled("git.commit-all"));
    assert!(staging.end(DONE));
    shell.answer_reads(&snapshot);
    assert!(shell.next_operation().is_none(), "a refused commit does not run later");
    assert!(shell.is_enabled("git.commit-all"));
}

/// Covers GITBASE-095: the user is told which file is in the way and when it may be removed.
#[test]
fn stage_when_the_repository_stays_locked_should_say_what_to_do() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let message = GitMessage::from_output(b"fatal: Unable to create '/work/Shop/.git/index.lock': File exists.\n\nAnother git process seems to be running.");
    shell.run("git.stage-all", &[]);

    // Act
    let ended = shell.end_next_operation(OperationOutcome::Failed { reason: FailureReason::Locked, message }, &snapshot);

    // Assert
    let text = field(&shell.repository(), "/message/text").unwrap_or_default().to_string();
    assert_eq!(ended, Ok(()));
    assert!(["/work/Shop/.git/index.lock", "removed", "no Git is running"].iter().all(|part| text.contains(part)), "{text}");
}

/// Covers GITBASE-082: an agent can read about the last 20 operations.
#[test]
fn stage_when_run_very_often_should_keep_the_last_20_operations() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let mut numbers = Vec::new();

    // Act
    for _ in 0..25 {
        numbers.extend(number(&shell.run("git.stage-all", &[])));
        shell.end_next_operation(DONE, &snapshot).expect("the operation runs");
    }

    // Assert
    let kept: Vec<Value> =
        shell.repository().get("operations").and_then(Value::as_array).into_iter().flatten().filter_map(|operation| field(operation, "/number")).collect();
    let expected: Vec<Value> = numbers.iter().skip(5).map(|number| json!(number)).collect();
    assert_eq!(numbers.len(), 25);
    assert_eq!(kept, expected);
}

/// Covers GITBASE-034: a failure stays until it is closed or an operation succeeds.
#[test]
fn close_message_when_an_operation_failed_should_take_the_message_away() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let message = |shown: &GitShell| field(&shown.repository(), "/message");
    let fail = |failing: &mut GitShell| {
        failing.run("git.stage-all", &[]);
        failing.end_next_operation(failed("fatal: no"), &snapshot)
    };
    fail(&mut shell).expect("the operation runs");
    let after_failing = message(&shell);

    // Act
    let outcome = shell.run("git.close-message", &[]);

    // Assert
    let after_closing = message(&shell);
    fail(&mut shell).expect("the operation runs");
    shell.run("git.stage-all", &[]);
    let while_running = message(&shell);
    shell.end_next_operation(DONE, &snapshot).expect("the operation runs");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(after_failing.is_some_and(|bar| !bar.is_null()));
    assert_eq!(after_closing, Some(Value::Null));
    assert!(while_running.is_some_and(|bar| !bar.is_null()), "a failure stays while the next operation runs");
    assert_eq!(message(&shell), Some(Value::Null), "an operation succeeded");
    assert!(!refusal(&shell.run("git.close-message", &[])).is_empty(), "there is nothing to close");
}

/// Covers GITBASE-032.
#[test]
fn cancel_operation_when_a_commit_runs_should_stop_it_and_keep_the_message() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.run("git.set-commit-message", &[("text", "message")]);
    let number = number(&shell.run("git.commit-all", &[]));
    let operation = shell.next_operation().expect("the commit runs");
    let can_cancel = field(&shell.repository(), "/runningOperation/canCancel");

    // Act
    let outcome = shell.run("git.cancel-operation", &[]);

    // Assert
    assert_eq!(can_cancel, Some(json!(true)));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(operation.is_cancelled());
    assert_eq!(result(&shell, number), Some(json!("running")), "it has not ended yet");
    assert!(operation.end(OperationOutcome::Cancelled));
    shell.answer_reads(&snapshot);
    assert_eq!(result(&shell, number), Some(json!("cancelled")));
    assert_eq!(shell.commit_message(), "message");
}

/// Covers GITBASE-032 and AGENTS.md rule 30.
#[test]
fn cancel_operation_when_nothing_can_be_cancelled_should_be_refused() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

    // Act
    let while_idle = shell.run("git.cancel-operation", &[]);
    let number = number(&shell.run("git.stage-all", &[]));
    let while_staging = shell.run("git.cancel-operation", &[]);

    // Assert
    assert!(!refusal(&while_idle).is_empty(), "{while_idle:?}");
    assert!(!refusal(&while_staging).is_empty(), "{while_staging:?}");
    shell.end_next_operation(DONE, &snapshot).expect("staging goes on");
    assert_eq!(result(&shell, number), Some(json!("succeeded")));
}

/// Covers GITBASE-031: when the standing text changes while an operation names itself in the status bar, the operation's end takes its name away and
/// leaves the new standing text.
#[test]
fn stage_when_standing_text_changes_while_it_is_named_should_put_the_status_bar_back() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let text = |shown: &GitShell| shown.context.read(StatusMessage::text).to_string();
    let standing = |shown: &GitShell| shown.context.read(StatusMessage::standing_text).as_deref().map(str::to_owned);
    let before = text(&shell);
    shell.run("git.stage-all", &[]);
    shell.pass(Duration::from_millis(600));
    let named = text(&shell);
    shell.context.update(|app| StatusMessage::set_standing_text(app, Some("2 of 5".into())));

    // Act
    shell.end_next_operation(DONE, &snapshot).expect("the operation runs");

    // Assert
    assert!(named != before && named.to_lowercase().contains("stag"), "the operation named itself: {named:?}");
    assert_eq!(text(&shell), before, "the operation's name is gone");
    assert_eq!(standing(&shell), Some("2 of 5".to_owned()), "what stands in front stays");
}

/// Covers GITBASE-015 and GITBASE-032: after another solution is opened, git.cancel-operation is disabled and does not stop the hidden repository's
/// operation.
#[test]
fn cancel_operation_when_another_solution_is_opened_should_not_cancel_the_hidden_operation() {
    // Arrange
    let snapshot = simple_snapshot();
    let other = RepositorySnapshot { top_folder: work_path("../Another"), ..simple_snapshot() };
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.run("git.set-commit-message", &[("text", "message")]);
    shell.run("git.commit-all", &[]);
    let operation = shell.next_operation().expect("the commit runs");

    // Act
    shell.open_solution(&other.top_folder);
    shell.answer_reads(&other);
    let is_enabled = shell.is_enabled("git.cancel-operation");
    let outcome = shell.run("git.cancel-operation", &[]);

    // Assert
    assert!(!is_enabled, "the new solution offers no Cancel");
    assert!(!refusal(&outcome).is_empty(), "cancelling is refused: {outcome:?}");
    assert!(!operation.is_cancelled(), "the commit of the hidden repository goes on");
    assert_eq!(field(&shell.repository(), "/runningOperation"), Some(Value::Null));
}

/// Covers GITBASE-031: the status bar names an operation only when it takes longer than half a second.
#[test]
fn stage_when_it_takes_long_should_be_named_in_the_status_bar() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let text = |shown: &GitShell| shown.context.read(StatusMessage::text).to_string();
    let before = text(&shell);
    shell.run("git.stage-all", &[]);

    // Act
    shell.pass(Duration::from_millis(400));
    let early = text(&shell);
    shell.pass(Duration::from_millis(200));
    let late = text(&shell);

    // Assert
    shell.end_next_operation(DONE, &snapshot).expect("the operation runs");
    assert_eq!(early, before);
    assert!(late != before && late.to_lowercase().contains("stag"), "{late}");
    assert_eq!(text(&shell), before, "the text goes with the operation");
}

/// Covers GITBASE-015 and GITBASE-031: when another solution is opened while an operation names itself in the status bar, the status bar is put back
/// and the operation's end does not write over it again.
#[test]
fn stage_when_another_solution_is_opened_while_it_is_named_should_put_the_status_bar_back() {
    // Arrange
    let snapshot = simple_snapshot();
    let other = RepositorySnapshot { top_folder: work_path("../Another"), ..simple_snapshot() };
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let text = |shown: &GitShell| shown.context.read(StatusMessage::text).to_string();
    let before = text(&shell);
    let number = number(&shell.run("git.stage-all", &[]));
    shell.pass(Duration::from_millis(600));
    let named = text(&shell);

    // Act
    shell.open_solution(&other.top_folder);
    shell.answer_reads(&other);
    let after_switch = text(&shell);
    shell.context.update(|app| StatusMessage::set(app, "untouched"));
    let _ended = shell.next_operation().expect("the first operation runs").end(DONE);
    shell.answer_reads(&other);

    // Assert
    assert!(number.is_some());
    assert!(named != before && named.to_lowercase().contains("stag"), "the operation named itself: {named:?}");
    assert_eq!(after_switch, before, "the new solution's status bar is as it was before the operation");
    assert_eq!(text(&shell), "untouched", "the operation's end leaves what came after it");
}

/// Covers GITBASE-015 and GITBASE-031: an operation whose solution is replaced before it takes long never names itself in the new solution's status bar.
#[test]
fn stage_when_its_solution_is_gone_before_it_is_named_should_not_name_itself_later() {
    // Arrange
    let snapshot = simple_snapshot();
    let other = RepositorySnapshot { top_folder: work_path("../Another"), ..simple_snapshot() };
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let text = |shown: &GitShell| shown.context.read(StatusMessage::text).to_string();
    let before = text(&shell);
    shell.run("git.stage-all", &[]);

    // Act
    shell.open_solution(&other.top_folder);
    shell.answer_reads(&other);
    shell.pass(Duration::from_millis(600));

    // Assert
    assert_eq!(text(&shell), before, "the new solution's status bar stays as it was");
    assert_eq!(field(&shell.repository(), "/runningOperation"), Some(Value::Null));
}

/// Covers GITBASE-033: closing the solution gives an operation five seconds and then cancels it, if it can be cancelled.
#[test]
fn close_when_an_operation_runs_should_cancel_it_only_after_five_seconds() {
    // Arrange
    for (command, can_be_cancelled) in [("git.commit-all", true), ("git.stage-all", false)] {
        let mut shell = GitShell::with_snapshot(&simple_snapshot()).expect("the repository is read");
        shell.run("git.set-commit-message", &[("text", "message")]);
        shell.run(command, &[]);
        let operation = shell.next_operation().expect("the operation runs");

        // Act
        shell.close_solution();

        // Assert
        shell.pass(Duration::from_millis(4_500));
        let is_cancelled_early = operation.is_cancelled();
        shell.pass(Duration::from_secs(1));
        assert!(!is_cancelled_early, "case: {command}");
        assert_eq!(operation.is_cancelled(), can_be_cancelled, "case: {command}");
        let _is_wanted = operation.end(DONE);
        shell.context.run_until_parked();
        assert_eq!(field(&shell.repository(), "/status"), Some(json!("no-solution")), "case: {command}");
    }
}

/// Covers GITBASE-095: exiting waits for an operation, but not for ever and without ending it, and not for a read.
#[test]
fn finish_operations_when_called_should_wait_for_the_operation_for_at_most_ten_seconds() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let service = shell.service.clone().expect("the service is there");

    // Act
    shell.refresh();
    let while_reading = service.update(&mut shell.context, GitService::finish_operations);
    shell.context.run_until_parked();
    shell.answer_reads(&snapshot);
    shell.run("git.stage-all", &[]);
    let until_it_ends = service.update(&mut shell.context, GitService::finish_operations);
    shell.context.run_until_parked();
    let is_ready_early = until_it_ends.is_ready();
    shell.end_next_operation(DONE, &snapshot).expect("the operation runs");
    shell.run("git.set-commit-message", &[("text", "message")]);
    shell.run("git.commit-all", &[]);
    let until_time_is_up = service.update(&mut shell.context, GitService::finish_operations);
    shell.pass(Duration::from_millis(9_500));
    let is_ready_before_time = until_time_is_up.is_ready();
    shell.pass(Duration::from_secs(1));

    // Assert
    assert!(while_reading.is_ready(), "a read is ended, not waited for");
    assert_eq!((is_ready_early, until_it_ends.is_ready()), (false, true));
    assert_eq!((is_ready_before_time, until_time_is_up.is_ready()), (false, true));
    assert!(shell.next_operation().is_some_and(|operation| !operation.is_cancelled()), "the commit finishes by itself");
}

/// Covers GITBASE-004 and AGENTS.md rule 30: without a usable repository nothing starts, and the reason is said.
#[test]
fn commands_when_there_is_no_usable_repository_should_be_disabled_and_say_why() {
    // Arrange
    let commands = ["git.stage-all", "git.unstage-all", "git.commit-all", "git.commit-staged"];
    let readings = [None, Some(RepositoryReading::NoRepository), Some(RepositoryReading::GitNotFound)];

    for reading in readings {
        let case = format!("{reading:?}");
        let mut shell = GitShell::new().expect("the service can be created");
        if let Some(read) = reading {
            shell.open_solution(&work_folder());
            shell.answer_next(read).expect("the read is wanted");
        }
        for command in commands {
            // Act
            let outcome = shell.run(command, &[]);

            // Assert
            assert!(!refusal(&outcome).is_empty(), "case: {case}, {command}: {outcome:?}");
            assert!(!shell.is_enabled(command), "case: {case}, {command}");
            assert!(shell.next_operation().is_none(), "case: {case}, {command}");
        }
    }
}

/// Covers GITBASE-015 and GITBASE-082: another solution shows neither the running operation nor the records of the repository that was closed.
#[test]
fn stage_when_another_solution_is_opened_should_leave_its_operations_out_of_the_new_repository_state() {
    // Arrange
    let original = simple_snapshot();
    let other = RepositorySnapshot { top_folder: work_path("../Another"), ..original.clone() };
    let mut shell = GitShell::with_snapshot(&original).expect("the repository is read");
    let outcome = shell.run("git.stage-all", &[]);
    let operation = shell.next_operation().expect("the operation runs");

    // Act
    shell.open_solution(&other.top_folder);
    shell.answer_reads(&other);
    let while_running = (field(&shell.repository(), "/runningOperation"), field(&shell.repository(), "/operations"));
    let _ended = operation.end(DONE);
    shell.answer_reads(&other);

    // Assert
    assert!(number(&outcome).is_some());
    assert_eq!(while_running, (Some(Value::Null), Some(json!([]))), "the operation of the closed repository does not show");
    assert_eq!(field(&shell.repository(), "/runningOperation"), Some(Value::Null));
    assert_eq!(field(&shell.repository(), "/operations"), Some(json!([])), "nor does its result");
}

/// Covers GITBASE-015, GITBASE-030 and GITBASE-033: operations that wait for their turn do not run after their solution was closed or another one was
/// opened, and say so when their repository is shown again.
#[test]
fn stage_when_its_solution_is_gone_should_not_run_the_operations_that_were_waiting() {
    // Arrange
    let original = sample_snapshot();
    let other = RepositorySnapshot { top_folder: work_path("../Another"), ..simple_snapshot() };

    for closed in [false, true] {
        let case = if closed { "closed" } else { "another solution" };
        let mut shell = GitShell::with_snapshot(&original).expect("the repository is read");
        let first_number = number(&shell.run("git.stage-all", &[]));
        let queued_number = number(&shell.run("git.stage", &[("path", &path("srcs.txt"))]));
        let first = shell.next_operation().expect("the first operation runs");
        assert!(shell.next_operation().is_none(), "the second one waits: {case}");

        // Act
        if closed {
            shell.close_solution();
        } else {
            shell.open_solution(&other.top_folder);
            shell.answer_reads(&other);
        }
        let _ended = first.end(DONE);
        shell.context.run_until_parked();
        if !closed {
            shell.answer_reads(&other);
        }
        let ran_next = shell.next_operation().is_some();
        shell.open_solution(&original.top_folder);
        shell.answer_reads(&original);

        // Assert
        assert!(first_number.is_some() && queued_number.is_some(), "case: {case}");
        assert!(!ran_next, "no waiting operation runs once its solution is gone: {case}");
        assert_eq!(result(&shell, queued_number), Some(json!("failed")), "the waiting operation did not pretend to work: {case}");
        assert!(shell.operation(queued_number.unwrap_or_default()).and_then(|operation| field(&operation, "/problem")).is_some(), "case: {case}");
    }
}

/// Covers GITBASE-030 and GITBASE-015: another solution in the same repository does not lose the staging operations that wait.
#[test]
fn stage_when_another_solution_in_the_same_repository_is_opened_should_keep_the_waiting_operations() {
    // Arrange
    let snapshot = sample_snapshot();
    let nested = work_path("nested");
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let first_number = number(&shell.run("git.stage-all", &[]));
    let queued_number = number(&shell.run("git.stage", &[("path", &path("srcs.txt"))]));
    let first = shell.next_operation().expect("the first operation runs");
    assert!(shell.next_operation().is_none(), "the second one waits");

    // Act
    shell.open_solution(&nested);
    shell.answer_reads(&snapshot);
    let _ended = first.end(DONE);
    let queued = shell.next_operation();

    // Assert
    assert!(first_number.is_some() && queued_number.is_some());
    assert_eq!(queued.as_ref().map(described), Some(("stage", vec!["srcs.txt".to_owned()])), "the waiting operation runs");
    assert!(queued.is_some_and(|operation| operation.end(DONE)));
    shell.answer_reads(&snapshot);
    assert_eq!(result(&shell, queued_number), Some(json!("succeeded")), "it was not dropped");
}

/// Covers GITBASE-096.
#[test]
fn set_identity_when_given_a_name_and_an_address_should_hand_them_to_git() {
    // Arrange
    let snapshot = simple_snapshot();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let refused = [("", "ada@example.invalid"), ("  ", "ada@example.invalid"), ("Ada Example", ""), ("Ada\nExample", "ada@example.invalid")];

    // Act
    let outcome = shell.run("git.set-identity", &[("name", "Ada Example"), ("email", "ada@example.invalid")]);

    // Assert
    let operation = shell.next_operation().expect("the operation runs");
    assert!(number(&outcome).is_some(), "{outcome:?}");
    assert_eq!(described(&operation), ("set-identity", vec!["Ada Example".to_owned(), "ada@example.invalid".to_owned()]));
    assert!(operation.end(DONE));
    shell.answer_reads(&snapshot);
    for (name, email) in refused {
        let refusing = shell.run("git.set-identity", &[("name", name), ("email", email)]);
        assert!(!refusal(&refusing).is_empty(), "case: {name:?} {email:?}");
        assert!(shell.next_operation().is_none(), "case: {name:?} {email:?}");
    }
}

/// Covers GITBASE-087 and GITBASE-096: what an agent needs a permission for. People need none, as the other tests show.
#[test]
fn create_when_called_should_register_what_agents_may_do() {
    // Arrange
    let needs_commit = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]);
    let cases = [
        ("git.refresh", AgentAccess::Harmless),
        ("git.stage", AgentAccess::Harmless),
        ("git.stage-all", AgentAccess::Harmless),
        ("git.unstage", AgentAccess::Harmless),
        ("git.unstage-all", AgentAccess::Harmless),
        ("git.set-commit-message", AgentAccess::Harmless),
        ("git.close-message", AgentAccess::Harmless),
        ("git.cancel-operation", needs_commit),
        ("git.commit-all", needs_commit),
        ("git.commit-staged", needs_commit),
        ("git.set-identity", needs_commit),
    ];

    // Act
    let shell = GitShell::new().expect("the service can be created");

    // Assert
    for (id, expected) in cases {
        let access = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).map(|command| command.agent_access);
        assert_eq!(access, Some(expected), "case: {id}");
    }
    assert!(shell.context.read(CommandDispatcher::permissions).contains(&COMMIT), "the user can turn it on where all permissions are");
}

/// Covers GITCHANGES-060, GITCHANGES-061 and GITCHANGES-037 with the installed Git, from the commands to the states.
#[test]
fn commands_when_git_is_installed_should_change_the_repository() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a\n").expect("git works");
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    repository.write("b.txt", "new\n").expect("the folder is writable");
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    let counts = |shown: &GitShell| field(&shown.repository(), "/fileCounts");
    let name = |file: &Path| file.to_string_lossy().into_owned();

    // Act
    shell.run("git.stage-all", &[]);
    shell.finish_reading();
    let after_staging = counts(&shell);
    shell.run("git.unstage", &[("path", &name(&repository.path("b.txt")))]);
    shell.finish_reading();
    let after_unstaging = counts(&shell);
    shell.run("git.set-commit-message", &[("text", "from Rustide")]);
    shell.run("git.commit-staged", &[]);
    shell.finish_reading();

    // Assert
    let state = shell.repository();
    let text = field(&state, "/message/text").unwrap_or_default().to_string();
    let commit = repository.git(["rev-parse", "--short", "HEAD"]).expect("git works");
    assert_eq!(after_staging, Some(json!({ "unmerged": 0, "staged": 2, "changes": 0 })));
    assert_eq!(after_unstaging, Some(json!({ "unmerged": 0, "staged": 1, "changes": 1 })));
    assert_eq!(counts(&shell), Some(json!({ "unmerged": 0, "staged": 0, "changes": 1 })), "state: {state}");
    assert_eq!(repository.git(["log", "--format=%s", "-1"]).ok().as_deref(), Some("from Rustide"));
    assert!(text.contains(&commit), "{text} names {commit}");
    assert_eq!(shell.commit_message(), "");
    shell.pass(PAUSE);
}
