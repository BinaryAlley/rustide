//! Behavior tests for amending the last commit in the Git Changes window (specs/git/git-changes.md, GITCHANGES-070 to GITCHANGES-074, GITBASE-060,
//! GITBASE-063, GITBASE-084).

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{
    ChangeKind, ChangeSection, CommitCounts, CommitScope, FailureReason, GitMessage, GitOperation, LastCommit, OngoingOperation, OngoingOperationKind,
    OperationOutcome, OperationStep, RepositoryReading, fixtures::RepositorySnapshotOverrides,
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    changes_window::{COMMIT_BUTTON, ChangesWindow, modified, snapshot_of, snapshot_with, staged},
    git_shell::{changed, work_folder},
};

/// Returns the confirmations the amend check box shows in the state.
fn amend(changes: &ChangesWindow) -> Value {
    changes.field("/amend").unwrap_or_default()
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

/// Returns the operation that was started, if any.
fn started(changes: &ChangesWindow) -> Option<GitOperation> {
    changes.git.shell.next_operation().map(|operation| operation.operation().clone())
}

/// Runs a command as an agent, as `CommandDispatcher::run_for` does.
fn run_as_agent(app: &mut App, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
}

/// Returns the snapshot of the repository `Shop` on the branch `branch`, whose last commit is `commit`, with the short id `short_id` and the message
/// `message`, which is on the server when `is_on_server`.
fn snapshot_on_branch(branch: &str, commit: &str, short_id: &str, message: &str, is_on_server: bool) -> rustide_git::RepositorySnapshot {
    snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some(branch.to_owned())),
        commit: Override::Fixed(Some(commit.to_owned())),
        last_commit: Override::Fixed(Some(LastCommit { short_id: short_id.to_owned(), message: message.to_owned() })),
        commit_counts: Override::Fixed(Some(CommitCounts { outgoing: u64::from(!is_on_server), incoming: 0 })),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Covers GITCHANGES-070, GITCHANGES-071 and GITCHANGES-073: the Amend check box is right of the Commit button, ticking it puts the last commit's message
/// into an empty message box and shows its short id, and unticking takes both away while the message was not edited.
#[test]
fn toggle_amend_when_ticked_with_an_empty_message_should_fill_it_and_show_the_short_id() {
    // Arrange
    let snapshot = snapshot_on_branch("main", "0123456789abcdef0123456789abcdef01234567", "01234567", "The last commit", false);
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

    // Act
    let before = amend(&changes);
    changes.click("git-amend");
    let after_tick = amend(&changes);
    let message_after_tick = changes.message();
    let short_id_drawn = changes.is_drawn("git-amend-commit");
    changes.click("git-amend");
    let after_untick = (amend(&changes), changes.message(), changes.is_drawn("git-amend-commit"));

    // Assert
    let commit_button = changes.bounds(COMMIT_BUTTON);
    let amend_button = changes.bounds("git-amend");
    assert!(commit_button.right() <= amend_button.left(), "right of the Commit button: {commit_button:?}, {amend_button:?}");
    assert_eq!(before.get("isChecked"), Some(&json!(false)), "{before}");
    assert_eq!(before.get("label"), Some(&json!("Amend")));
    assert_eq!(before.get("isEnabled"), Some(&json!(true)));
    assert_eq!(after_tick.get("isChecked"), Some(&json!(true)), "{after_tick}");
    assert_eq!(after_tick.get("shortId"), Some(&json!("01234567")), "{after_tick}");
    assert_eq!(message_after_tick, "The last commit");
    assert!(short_id_drawn, "the short id is shown after the label");
    assert_eq!(
        after_untick,
        (json!({ "label": "Amend", "isChecked": false, "isEnabled": true, "isVisible": true, "isImplemented": true, "shortId": null }), String::new(), false)
    );
}

/// Covers GITCHANGES-071: unticking keeps a message that was edited or was there already; ticking leaves a message that was there already.
#[test]
fn toggle_amend_when_the_message_was_edited_or_was_there_should_keep_it() {
    // Arrange
    let snapshot = snapshot_on_branch("main", "0123456789abcdef0123456789abcdef01234567", "01234567", "The last commit", false);
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

    // Act
    changes.run("git.set-commit-message", &[("text", "My own message")]);
    changes.click("git-amend");
    let kept_on_tick = changes.message();
    changes.click("git-amend");
    let kept_on_untick = changes.message();
    changes.click("git-amend");
    changes.run("git.set-commit-message", &[("text", "Edited message")]);
    changes.click("git-amend");
    let edited_after_untick = changes.message();

    // Assert
    assert_eq!(kept_on_tick, "My own message");
    assert_eq!(kept_on_untick, "My own message", "unticking keeps a message it did not put in");
    assert_eq!(edited_after_untick, "Edited message", "unticking keeps an edited message");
}

/// Covers GITCHANGES-072: while it is ticked, Commit is enabled without any change and amends with the message; with something staged it commits what is
/// staged, and Commit All amends with all changes.
#[test]
fn commit_when_amend_is_ticked_should_be_enabled_without_changes_and_send_an_amend() {
    // Arrange
    let snapshot = snapshot_with(Vec::new());
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    let before_enabled = changes.field("/commitButton/isEnabled");

    // Act
    changes.run("git.toggle-amend", &[]);
    let enabled_without_changes = changes.field("/commitButton/isEnabled");
    let label_without_changes = changes.text("/commitButton/label");
    changes.click(COMMIT_BUTTON);
    let without_changes = started(&changes);

    // Assert
    assert_eq!(before_enabled, Some(json!(false)));
    assert_eq!((enabled_without_changes, label_without_changes.as_str()), (Some(json!(true)), "Commit All"));
    assert!(
        matches!(&without_changes, Some(GitOperation::Amend { message, scope: CommitScope::AllChanges }) if message == "The last commit"),
        "{without_changes:?}"
    );

    // Arrange
    let mut staged_changes = ChangesWindow::with_files(vec![staged("a.txt")]).expect("the window opens");

    // Act
    staged_changes.run("git.toggle-amend", &[]);
    let label_with_staged = staged_changes.text("/commitButton/label");
    staged_changes.click(COMMIT_BUTTON);
    let with_staged = started(&staged_changes);

    // Assert
    assert_eq!(label_with_staged, "Commit Staged");
    assert!(matches!(&with_staged, Some(GitOperation::Amend { scope: CommitScope::Staged, .. })), "{with_staged:?}");
}

/// Covers GITCHANGES-073: the box is disabled in a repository without commits and hidden while a merge or the like is in progress.
#[test]
fn amend_when_there_are_no_commits_or_a_merge_is_in_progress_should_be_disabled_or_hidden() {
    // Arrange
    let without_commits = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        commit: Override::Fixed(None),
        last_commit: Override::Fixed(None),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut empty = ChangesWindow::with_snapshot(&without_commits).expect("the window opens");
    let merging = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        ongoing_operation: Override::Fixed(Some(OngoingOperation {
            kind: OngoingOperationKind::Merge,
            step: None::<OperationStep>,
            current: "main".to_owned(),
            incoming: "feature".to_owned(),
        })),
        ..RepositorySnapshotOverrides::default()
    });
    let mut hidden = ChangesWindow::with_snapshot(&merging).expect("the window opens");

    // Act
    let outcome = empty.run("git.toggle-amend", &[]);
    let state = amend(&empty);
    let disabled_drawn = empty.is_drawn("git-amend");

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "cannot tick it: {outcome:?}");
    assert_eq!(state.get("isChecked"), Some(&json!(false)));
    assert_eq!(state.get("isEnabled"), Some(&json!(false)));
    assert_eq!(state.get("isVisible"), Some(&json!(true)));
    assert!(disabled_drawn, "it is shown disabled");
    assert_eq!(amend(&hidden).get("isVisible"), Some(&json!(false)));
    assert!(!hidden.is_drawn("git-amend"), "it is hidden during a merge");
}

/// Covers GITCHANGES-070 and GITCHANGES-071: a commit that succeeds clears the box and the message; one that fails keeps both.
#[test]
fn commit_when_amend_succeeds_or_fails_should_clear_or_keep_the_box_and_the_message() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    changes.run("git.toggle-amend", &[]);
    changes.click(COMMIT_BUTTON);

    // Act
    changes
        .git
        .shell
        .end_next_operation(OperationOutcome::Succeeded { commit: Some("0123456".to_owned()) }, &snapshot_with(Vec::new()))
        .expect("the amend ends");
    let after_success = (amend(&changes), changes.message());

    // Arrange
    changes.run("git.toggle-amend", &[]);
    changes.click(COMMIT_BUTTON);

    // Act
    let failed = OperationOutcome::Failed { reason: FailureReason::Other, message: GitMessage::from_output(b"fatal: nope") };
    changes.git.shell.end_next_operation(failed, &snapshot_with(vec![modified("a.txt")])).expect("the amend fails");
    let after_failure = (amend(&changes), changes.message());

    // Assert
    assert_eq!(after_success.0.get("isChecked"), Some(&json!(false)), "{:?}", after_success.0);
    assert_eq!(after_success.1, "", "the message box is emptied after the commit");
    assert_eq!(after_failure.0.get("isChecked"), Some(&json!(true)), "{:?}", after_failure.0);
    assert_eq!(after_failure.1, "The last commit", "the message stays after a failure");
}

/// Covers GITCHANGES-074, GITBASE-060, GITBASE-061 and GITBASE-063: when the last commit is on the server, amending asks first with the branch and the
/// commit, Cancel is the default, nothing starts while asked, and changed facts ask again.
#[test]
fn commit_when_amending_a_commit_on_the_server_should_ask_first_and_check_the_facts_again() {
    // Arrange
    let snapshot = snapshot_on_branch("main", "0123456789abcdef0123456789abcdef01234567", "01234567", "The first work", true);
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    changes.run("git.toggle-amend", &[]);

    // Act
    let asked = changes.run("git.commit-all", &[]);
    let shown = question(&changes);
    let labels: Vec<String> =
        shown.get("answers").and_then(Value::as_array).into_iter().flatten().filter_map(|answer| answer.get("label")?.as_str().map(str::to_owned)).collect();
    let answers = shown.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let cancel_is_default =
        answers.iter().filter(|answer| answer.get("isDefault") == Some(&json!(true))).all(|answer| answer.get("label") == Some(&json!("Cancel")));
    let nothing_while_asked = changes.git.shell.next_operation().is_none();
    let canceled = answer(&mut changes, "cancel");
    let after_cancel = changes.git.shell.next_operation().is_none();
    changes.run("git.commit-all", &[]);
    let first = question(&changes);
    let new_snapshot = snapshot_on_branch("feature", "fedcba9876543210fedcba9876543210fedcba98", "fedcba98", "Other work", true);
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(new_snapshot))).expect("the repository is read");
    answer(&mut changes, "amend");
    let second = question(&changes);
    let nothing_while_changed = changes.git.shell.next_operation().is_none();
    answer(&mut changes, "amend");

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(shown.get("kind"), Some(&json!("git.amend-on-server")), "{shown}");
    assert_eq!(shown.get("title"), Some(&json!("Amend Commit")));
    assert_eq!(labels, ["Amend", "Cancel"]);
    assert!(cancel_is_default, "Cancel is the default: {answers:?}");
    let text = shown.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("main") && text.to_lowercase().contains("server") && text.contains("old"), "names the branch and the danger: {text}");
    assert_eq!(shown.pointer("/items/0/text"), Some(&json!("01234567")), "the commit is listed: {shown}");
    assert!(nothing_while_asked, "nothing runs while asked");
    assert!(matches!(canceled, CommandOutcome::Completed), "{canceled:?}");
    assert!(after_cancel, "Cancel starts nothing");
    assert_eq!(second.get("kind"), Some(&json!("git.amend-on-server")));
    assert_ne!(second.get("id"), first.get("id"));
    assert!(
        second.get("question").and_then(Value::as_str).is_some_and(|question_text| question_text.contains("feature")),
        "asked again with the new branch: {second}"
    );
    assert!(nothing_while_changed, "nothing runs while the facts changed");
    assert!(matches!(started(&changes), Some(GitOperation::Amend { .. })), "the amend starts once answered");
}

/// Covers GITBASE-084 and ADR 0006: an agent needs the permission Commit to tick Amend and to give the answer that amends a commit on the server.
#[test]
fn amend_when_an_agent_asks_without_the_commit_permission_should_be_refused() {
    // Arrange
    let snapshot = snapshot_on_branch("main", "0123456789abcdef0123456789abcdef01234567", "01234567", "The first work", true);
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    changes.run("git.toggle-amend", &[]);
    changes.run("git.commit-all", &[]);
    let number = question(&changes).get("id").map_or_default(Value::to_string);

    // Act
    let ticking = changes.git.shell.context.update(|app| run_as_agent(app, "git.toggle-amend", &[]));
    let amending = changes.git.shell.context.update(|app| run_as_agent(app, "window.answer-question", &[("question", &number), ("answer", "amend")]));
    let canceling = changes.git.shell.context.update(|app| run_as_agent(app, "window.answer-question", &[("question", &number), ("answer", "cancel")]));

    // Assert
    match ticking {
        CommandOutcome::Failed { message } => assert!(message.contains("Commit"), "{message}"),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("ticking is refused: {other:?}"),
    }
    match amending {
        CommandOutcome::Failed { message } => assert!(message.contains("Commit"), "{message}"),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("amending is refused: {other:?}"),
    }
    assert!(matches!(canceling, CommandOutcome::Completed), "Cancel is always allowed: {canceling:?}");
    assert!(changes.git.shell.next_operation().is_none());
}

/// Covers GITCHANGES-073: a repository that has a commit shows the box, also when the only change is a new file.
#[test]
fn amend_state_when_a_file_is_added_should_still_show_the_box() {
    let changes = ChangesWindow::with_files(vec![changed("new.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");
    assert_eq!(amend(&changes).get("isVisible"), Some(&json!(true)));
}
