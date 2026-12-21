//! Integration tests for the branch repairs of the stage 6 sweep (specs/git/branches.md, GITBRANCH-033, GITBRANCH-040; specs/git/shared-behavior.md,
//! GITBASE-063).

#![expect(clippy::expect_used, reason = "the tests set up a real repository and open the window; a setup that fails must fail the test")]

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::repository_window::{RepositoryWindow, example_repository};

/// Returns a repository whose checked-out commit made a commit on no branch, with the window open and the branches read.
fn detached_window() -> (RepositoryWindow, String) {
    let repo = example_repository();
    repo.git(["checkout", "--quiet", "--detach", "HEAD"]).expect("a commit is checked out instead of a branch");
    repo.commit_file("detached.txt", "detached\n").expect("a commit is made on no branch");
    let commit = repo.git(["rev-parse", "HEAD"]).expect("the detached commit");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    window.wait_state("git.branches", |state| {
        state.get("isReading") == Some(&json!(false)) && state.get("branchCount").and_then(Value::as_u64).is_some_and(|count| count > 0)
    });
    (window, commit)
}

/// Covers GITBRANCH-033: checking out a branch while commits belong to no branch asks with Cancel as the default, Cancel changes nothing, and Checkout
/// switches to the branch.
#[test]
fn checkout_branch_when_commits_on_no_branch_would_be_lost_should_cancel_or_check_out_on_answer() {
    // Arrange
    let (mut window, commit) = detached_window();

    // Act
    let asked = window.run("git.checkout-branch", &[("branch", "main")]);
    let question = window.wait_question("git.checkout-leaving-commits");
    let cancel = question
        .get("answers")
        .and_then(Value::as_array)
        .and_then(|answers| answers.iter().find(|answer| answer.get("id") == Some(&json!("cancel"))))
        .cloned()
        .unwrap_or(Value::Null);
    let canceled = window.answer("cancel");
    window.settle();
    let branch_after_cancel = window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let head_after_cancel = window.repo.git(["rev-parse", "HEAD"]).ok();
    drop(window.run("git.checkout-branch", &[("branch", "main")]));
    drop(window.wait_question("git.checkout-leaving-commits"));
    let answered = window.answer("checkout");
    let switched = window.wait_history(|state| state.get("title").and_then(Value::as_str).is_some_and(|title| title.ends_with("(main)")));
    let branch_after_checkout = window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "the question opens: {asked:?}");
    assert_eq!(question.get("kind"), Some(&json!("git.checkout-leaving-commits")));
    assert_eq!(cancel.get("isDefault"), Some(&json!(true)), "Cancel is the default when commits would be lost: {question}");
    assert_eq!(cancel.get("isWayOut"), Some(&json!(true)), "{question}");
    assert!(matches!(canceled, CommandOutcome::Completed | CommandOutcome::Asked { .. }), "{canceled:?}");
    assert_eq!(branch_after_cancel.trim(), "HEAD", "Cancel leaves the detached commit checked out");
    assert_eq!(head_after_cancel.as_deref(), Some(commit.as_str()), "Cancel changes nothing");
    assert!(matches!(answered, CommandOutcome::Completed | CommandOutcome::Asked { .. } | CommandOutcome::Started { .. }), "{answered:?}");
    assert_eq!(branch_after_checkout.trim(), "main", "Checkout switches to the branch");
    assert!(switched.get("title").and_then(Value::as_str).is_some_and(|title| title.ends_with("(main)")), "{switched}");
}

/// Covers GITBRANCH-033: "New Branch..." opens the New Branch dialog for the detached commit, and a new branch made from that commit keeps the commits.
#[test]
fn checkout_branch_when_new_branch_is_answered_should_open_the_dialog_for_the_detached_commit() {
    // Arrange
    let (mut window, commit) = detached_window();

    // Act
    let asked = window.run("git.checkout-branch", &[("branch", "main")]);
    drop(window.wait_question("git.checkout-leaving-commits"));
    let answered = window.answer("new-branch");
    window.git.window.run_until_parked();
    let dialog = window.git.state("git.branch-dialog");
    let branch_after = window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let created = window.run("git.new-branch", &[("name", "saved"), ("based-on", &commit), ("checkout", "true")]);
    window.settle();
    let saved = window.repo.git(["rev-parse", "saved"]).ok();
    let branch_after_create = window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert!(matches!(answered, CommandOutcome::Completed | CommandOutcome::Asked { .. }), "{answered:?}");
    assert_eq!(dialog.get("kind"), Some(&json!("new")), "{dialog}");
    assert_eq!(dialog.get("basedOn"), Some(&json!(commit)), "the dialog starts at the commit on no branch: {dialog}");
    assert_eq!(branch_after.trim(), "HEAD", "answering New Branch checks nothing out");
    assert!(matches!(created, CommandOutcome::Started { .. }), "{created:?}");
    assert_eq!(saved.as_deref(), Some(commit.as_str()), "the new branch keeps the commits");
    assert_eq!(branch_after_create.trim(), "saved");
}

/// Covers GITBRANCH-033 and GITBASE-063: when another commit is made on no branch before the question is answered, the checkout waits and the question
/// comes again with the new count.
#[test]
fn checkout_branch_when_a_commit_was_added_before_the_answer_should_ask_again_with_the_new_count() {
    // Arrange
    let (mut window, _commit) = detached_window();
    drop(window.run("git.checkout-branch", &[("branch", "main")]));
    let first = window.wait_question("git.checkout-leaving-commits");
    window.repo.commit_file("detached2.txt", "late\n").expect("another commit is made on no branch");
    let moved = window.repo.git(["rev-parse", "HEAD"]).expect("the new detached commit");
    drop(window.run("git.refresh", &[]));
    window.settle();

    // Act
    drop(window.answer("checkout"));
    let again = window.wait_question("git.checkout-leaving-commits");
    let branch_after = window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    drop(window.answer("cancel"));

    // Assert
    assert!(first.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("1 commit")), "{first}");
    assert!(
        again.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("2 commits")),
        "the question comes again with the new count: {again}"
    );
    assert_ne!(first.get("id"), again.get("id"), "the question is shown anew");
    assert_eq!(branch_after.trim(), "HEAD", "the checkout waits for an answer to the new question");
    assert_eq!(window.repo.git(["rev-parse", "HEAD"]).ok().as_deref(), Some(moved.as_str()));
}
