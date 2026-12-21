//! Unit tests for the question before deleting a branch (GITBRANCH-052, GITBASE-061, GITBASE-063).

use std::path::PathBuf;

use rustide_commands::CommandOrigin;
use rustide_testkit::Override;

use crate::{
    Branch, BranchCommit, BranchList, UniqueCommits,
    branch_question::{
        BRANCHES_STILL_READING, CANCEL_ANSWER, CHECKOUT_LEAVING_ANSWER, CHECKOUT_LEAVING_COMMITS_KIND, DELETE_ANSWER, DeleteFacts, LeavingCommitsFacts,
        NEW_BRANCH_ANSWER, checkout_leaving_commits_question, delete_question,
    },
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};

/// Returns a snapshot checked out on `branch`.
fn snapshot(branch: &str) -> crate::RepositorySnapshot {
    RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(PathBuf::from("/work/Shop")),
        branch: Override::Fixed(Some(branch.to_owned())),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns a local branch named `name` or a remote one.
fn branch(name: &str, is_remote: bool, follows: Option<&str>) -> Branch {
    Branch {
        name: name.to_owned(),
        is_remote,
        commit_id: "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d".to_owned(),
        date: "2026-12-19T10:30:00+00:00".to_owned(),
        author: "Ada Example <ada@example.invalid>".to_owned(),
        message: "A commit".to_owned(),
        follows: follows.map(str::to_owned),
        outgoing: None,
        incoming: None,
    }
}

/// Returns a list with `feature` following `origin/feature`, with `unique` commits of its own.
fn list(unique: UniqueCommits) -> BranchList {
    BranchList {
        branches: vec![branch("main", false, Some("origin/main")), branch("feature", false, Some("origin/feature")), branch("origin/feature", true, None)],
        unique_commits: [("feature".to_owned(), unique)].into_iter().collect(),
    }
}

#[test]
fn delete_facts_when_the_branch_is_missing_remote_only_or_current_should_say_why_it_cannot_be_deleted() {
    // Arrange
    let snapshot = snapshot("main");
    let listing = list(UniqueCommits { count: 0, newest: Vec::new() });

    // Act
    let missing_listing = DeleteFacts::of(&snapshot, None, "feature").map(|_| ());
    let missing = DeleteFacts::of(&snapshot, Some(&listing), "nope").map(|_| ());
    let remote = DeleteFacts::of(&snapshot, Some(&listing), "origin/feature").map(|_| ());
    let current = DeleteFacts::of(&snapshot, Some(&listing), "main").map(|_| ());
    let facts = DeleteFacts::of(&snapshot, Some(&listing), "feature").expect("feature can be deleted");

    // Assert
    assert_eq!(missing_listing, Err(BRANCHES_STILL_READING.to_owned()));
    assert_eq!(missing, Err("There is no branch named nope.".to_owned()));
    assert_eq!(remote, Err("origin/feature is a branch on a server. Branches on a server cannot be deleted yet.".to_owned()));
    assert_eq!(current, Err("The current branch cannot be deleted.".to_owned()));
    assert_eq!(facts.branch, "feature");
    assert_eq!(facts.commit, "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d");
    assert_eq!(facts.follows.as_deref(), Some("origin/feature"));
    assert_eq!(facts.top_folder, PathBuf::from("/work/Shop"));
}

#[test]
fn delete_label_when_there_are_commits_only_on_the_branch_should_name_their_number() {
    // Arrange
    let facts = |count| DeleteFacts {
        top_folder: PathBuf::from("/work/Shop"),
        branch: "feature".to_owned(),
        commit: "commit".to_owned(),
        follows: None,
        unique: UniqueCommits { count, newest: Vec::new() },
    };

    // Act
    let labels: Vec<String> = [0, 1, 2, 12].into_iter().map(|count| facts(count).delete_label()).collect();

    // Assert
    assert_eq!(labels, ["Delete Branch", "Delete Branch and 1 Commit", "Delete Branch and 2 Commits", "Delete Branch and 12 Commits"]);
}

#[test]
fn delete_question_when_there_are_commits_only_on_the_branch_should_name_them_and_say_what_stays() {
    // Arrange
    let newest: Vec<BranchCommit> = (0..5).map(|index| BranchCommit { id: format!("{:040}", index + 1), message: format!("Commit {index}") }).collect();
    let facts = DeleteFacts {
        top_folder: PathBuf::from("/work/Shop"),
        branch: "feature".to_owned(),
        commit: "commit".to_owned(),
        follows: Some("origin/feature".to_owned()),
        unique: UniqueCommits { count: 7, newest },
    };

    // Act
    let question = delete_question(&facts, CommandOrigin::User);
    let labels: Vec<&str> = question.labels.iter().map(|(_, label)| label.as_ref()).collect();

    // Assert
    assert_eq!(question.kind, "git.delete-branch");
    assert_eq!(question.title.as_ref(), "Delete Branch");
    assert!(question.text.contains("feature") && question.text.contains('7'), "{}", &question.text);
    let note = question.note.clone().unwrap_or_default();
    assert!(note.contains("origin/feature") && note.contains("stays"), "{note}");
    assert_eq!(question.items.len(), 5);
    let first = format!("{:?}", question.items[0]);
    assert!(first.contains("00000000") && first.contains("Commit 0"), "{first}");
    assert_eq!(labels, [facts.delete_label().as_str(), "Cancel"]);
    let answer_ids: Vec<&str> = question.labels.iter().map(|(id, _)| *id).collect();
    assert_eq!(answer_ids, [DELETE_ANSWER, CANCEL_ANSWER]);
}

#[test]
fn delete_question_when_no_commit_is_lost_should_say_so_and_not_mention_a_branch_on_the_server() {
    // Arrange
    let facts = DeleteFacts {
        top_folder: PathBuf::from("/work/Shop"),
        branch: "feature".to_owned(),
        commit: "commit".to_owned(),
        follows: None,
        unique: UniqueCommits { count: 0, newest: Vec::new() },
    };

    // Act
    let question = delete_question(&facts, CommandOrigin::User);

    // Assert
    assert!(question.text.contains("No commit is lost"), "{}", &question.text);
    assert_eq!(question.note.as_deref(), Some("Only the local branch is deleted."));
    assert_eq!(question.items.len(), 0);
}

#[test]
fn checkout_leaving_commits_question_when_one_commit_is_lost_should_name_it_and_offer_new_branch() {
    // Arrange
    let facts = LeavingCommitsFacts { top_folder: PathBuf::from("/work/Shop"), commit: "commit".to_owned(), target: "main".to_owned(), count: 1 };

    // Act
    let question = checkout_leaving_commits_question(&facts, CommandOrigin::User);
    let labels: Vec<(&str, &str)> = question.labels.iter().map(|(id, label)| (*id, label.as_ref())).collect();

    // Assert
    assert_eq!(question.kind, CHECKOUT_LEAVING_COMMITS_KIND);
    assert_eq!(question.title.as_ref(), "Checkout Branch");
    assert!(question.text.contains("1 commit") && question.text.contains("main"), "{}", question.text);
    assert!(question.text.contains("lost"), "{}", question.text);
    assert_eq!(labels, [(NEW_BRANCH_ANSWER, "New Branch..."), (CHECKOUT_LEAVING_ANSWER, "Checkout"), (CANCEL_ANSWER, "Cancel")]);
}

#[test]
fn checkout_leaving_commits_question_when_several_commits_are_lost_should_name_their_count() {
    // Arrange
    let facts = LeavingCommitsFacts { top_folder: PathBuf::from("/work/Shop"), commit: "commit".to_owned(), target: "feature".to_owned(), count: 3 };

    // Act
    let question = checkout_leaving_commits_question(&facts, CommandOrigin::User);

    // Assert
    assert!(question.text.contains("3 commits") && question.text.contains("feature"), "{}", question.text);
    assert!(question.text.contains("them"), "{}", question.text);
}
