//! Integration tests for the questions before checking out and creating branches (specs/git/shared-behavior.md, GITBASE-050, GITBASE-051, GITBASE-053,
//! GITBASE-060, GITBASE-084; specs/git/branches.md, GITBRANCH-021, GITBRANCH-042).

use std::collections::BTreeMap;

use gpui::Entity;
use rustide_commands::CommandOutcome;
use rustide_git::{
    Branch, BranchList, BranchListing, GitOperation,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::git_shell::{FakeDocumentView, GitShell, work_folder, work_path};

/// Returns a snapshot on `main`.
fn snapshot() -> rustide_git::RepositorySnapshot {
    RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns a branch named `name`.
fn branch(name: &str, commit: &str) -> Branch {
    Branch {
        name: name.to_owned(),
        is_remote: false,
        commit_id: commit.to_owned(),
        date: "2026-12-19T10:30:00+00:00".to_owned(),
        author: "Ada Example <ada@example.invalid>".to_owned(),
        message: format!("Message of {name}"),
        follows: None,
        outgoing: None,
        incoming: None,
    }
}

/// Returns the shell with the branch list loaded: `main` and `feature`.
#[expect(clippy::expect_used, reason = "the shell with the repository must be possible to create, or the test that asks for it fails")]
pub(crate) fn shell_with_branches() -> GitShell {
    let mut shell = GitShell::with_snapshot(&snapshot()).expect("the repository is read");
    shell.run("git.show-branch-picker", &[]);
    let read = shell.reader.next_branch_read().expect("the branches are read");
    let _answered = read.answer(BranchListing::Ready(Box::new(BranchList {
        branches: vec![branch("feature", "bbbb"), branch("main", "aaaa")],
        unique_commits: BTreeMap::default(),
    })));
    shell.context.run_until_parked();
    shell.run("git.close-branch-picker", &[]);
    shell
}

/// Returns the open question, or null when there is none.
fn question(shell: &GitShell) -> Value {
    let state = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or(Value::Null);
    if state.get("id").is_none_or(Value::is_null) { Value::Null } else { state }
}

/// Opens `name` with unsaved changes.
pub(crate) fn open_changed(shell: &mut GitShell, name: &str) -> Entity<FakeDocumentView> {
    let document = shell.open_document(&work_path(name));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.context.run_until_parked();
    document
}

/// Gives the open question `answer`.
fn answer(shell: &mut GitShell, answer: &str) -> CommandOutcome {
    let number = question(shell).get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Covers GITBASE-051 and GITBRANCH-021: checking out a branch asks about an open document with unsaved changes whose file is in the repository, with Cancel
/// as the way out and no permission needed to go on, and the checkout starts after the answer.
#[test]
fn checkout_branch_when_an_open_document_is_unsaved_should_ask_before_checking_out() {
    // Arrange
    let mut shell = shell_with_branches();
    let document = open_changed(&mut shell, "a.txt");

    // Act
    let asked = shell.run("git.checkout-branch", &[("branch", "feature")]);
    let opened = question(&shell);
    let labels = opened
        .get("answers")
        .and_then(Value::as_array)
        .map(|answers| answers.iter().filter_map(|answer| answer.get("label").and_then(Value::as_str).map(str::to_owned)).collect::<Vec<_>>());
    let started_while_asked = shell.next_operation().is_some();
    let answered = answer(&mut shell, "dont-save");
    let operation = shell.next_operation().map(|started| format!("{:?}", started.operation()));

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(opened.get("kind"), Some(&json!("git.save-before-checkout")));
    assert_eq!(opened.get("title"), Some(&json!("Checkout Branch")));
    assert_eq!(labels, Some(vec!["Save and Checkout".to_owned(), "Checkout Without Saving".to_owned(), "Cancel".to_owned()]));
    let cancel = opened
        .get("answers")
        .and_then(Value::as_array)
        .and_then(|answers| answers.iter().find(|answer| answer.get("label") == Some(&json!("Cancel"))).cloned());
    assert_eq!(cancel.and_then(|cancel| cancel.get("isWayOut").cloned()), Some(json!(true)));
    assert!(!started_while_asked, "nothing starts while the question is open");
    assert_eq!(answered, CommandOutcome::Completed);
    assert!(operation.as_deref().is_some_and(|operation| operation.contains("CheckoutBranch")), "{operation:?}");
    assert!(shell.context.read(|app| document.read(app).has_unsaved_changes()), "the editor keeps its changes");
}

/// Covers GITBRANCH-042: a new branch that starts at the current commit is checked out without asking about unsaved documents, because the changes stay.
#[test]
fn new_branch_when_it_starts_at_the_current_commit_should_ask_nothing_about_unsaved_documents() {
    // Arrange
    let mut shell = shell_with_branches();
    let _document = open_changed(&mut shell, "a.txt");

    // Act
    let outcome = shell.run("git.new-branch", &[("name", "topic"), ("based-on", "main"), ("checkout", "true")]);
    let operation = shell.next_operation().map(|started| started.operation().clone());

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(question(&shell), Value::Null);
    let created_topic = matches!(
        operation.as_ref(),
        Some(GitOperation::CreateBranch { name, is_checked_out: true, .. }) if name == "topic"
    );
    assert!(created_topic, "{operation:?}");
}
