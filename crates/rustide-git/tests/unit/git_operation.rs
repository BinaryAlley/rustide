//! Unit tests for [`BranchReference`] and for what a [`GitOperation`] changes.

use std::path::Path;

use rustide_workspace::{AgentChange, EvaluationCause, EvaluationGate, EvaluationWork};

use super::shown_name;
use crate::{BranchReference, CommitScope, GitOperation, RepositoryPath, ResetMode, StashApplyMode, StashKind};

/// Covers GITBRANCH-073: a whole name names exactly its branch, and a short one the local branch first.
#[test]
fn named_when_the_name_is_whole_or_short_should_return_the_branch_that_it_stands_for() {
    // Arrange
    let local = |name: &str| Some(BranchReference::Local(name.to_owned()));
    let remote = |name: &str| Some(BranchReference::Remote(name.to_owned()));
    let cases = [
        ("origin/both", local("origin/both")),
        ("refs/heads/origin/both", local("origin/both")),
        ("refs/remotes/origin/both", remote("origin/both")),
        ("origin/server", remote("origin/server")),
        ("refs/heads/origin/server", None),
        ("mine", local("mine")),
        ("refs/remotes/mine", None),
        ("refs/tags/mine", None),
        ("nowhere", None),
    ];

    for (name, expected) in cases {
        // Act
        let result = BranchReference::named(name, |short| ["mine", "origin/both"].contains(&short), |short| ["origin/server", "origin/both"].contains(&short));

        // Assert
        assert_eq!(result, expected, "case: {name}");
    }
}

/// Covers GITBRANCH-073: what a whole name begins with is not shown, and every other name stays as it is.
#[test]
fn shown_name_when_called_should_leave_out_only_what_a_whole_name_begins_with() {
    // Arrange
    let names = ["refs/heads/main", "refs/remotes/origin/main", "refs/tags/v1", "feature/refs/heads/x", "refs/stash"];

    // Act
    let shown = names.map(shown_name);

    // Assert
    assert_eq!(shown, ["main", "origin/main", "v1", "feature/refs/heads/x", "refs/stash"]);
}

#[test]
fn full_name_when_called_should_tell_branches_from_tags_and_commits() {
    // Arrange
    let local = BranchReference::Local("main".to_owned());
    let remote = BranchReference::Remote("origin/main".to_owned());
    let revision = BranchReference::Revision("v1.0".to_owned());

    // Act
    let names = [local.full_name(), remote.full_name(), revision.full_name()];

    // Assert
    assert_eq!(names, ["refs/heads/main", "refs/remotes/origin/main", "v1.0"]);
}

#[test]
fn is_remote_when_called_should_be_true_only_for_a_branch_on_a_server() {
    // Arrange
    let cases = [
        (BranchReference::Local("main".to_owned()), false),
        (BranchReference::Remote("origin/main".to_owned()), true),
        (BranchReference::Revision("v1.0".to_owned()), false),
    ];

    // Act
    let results: Vec<bool> = cases.iter().map(|(reference, _)| reference.is_remote()).collect();

    // Assert
    assert_eq!(results, cases.iter().map(|(_, expected)| *expected).collect::<Vec<_>>());
}

#[test]
fn kind_name_and_from_kind_and_name_when_called_should_round_trip_every_kind() {
    // Arrange
    let cases = [
        (BranchReference::Local("main".to_owned()), "local"),
        (BranchReference::Remote("origin/topic".to_owned()), "remote"),
        (BranchReference::Revision("abc123".to_owned()), "revision"),
    ];

    for (reference, kind) in cases {
        // Act
        let name = reference.kind_name();
        let rebuilt = BranchReference::from_kind_and_name(name, reference.name().to_owned());

        // Assert
        assert_eq!(name, kind);
        assert_eq!(rebuilt, Some(reference), "case: {kind}");
    }
}

#[test]
fn from_kind_and_name_when_kind_is_unknown_should_return_none() {
    // Act
    let result = BranchReference::from_kind_and_name("tag", "v1".to_owned());

    // Assert
    assert_eq!(result, None);
}

/// Covers DIAG-016: an operation that writes files can change them, and so can the user's hooks at a commit. What only moves the branch or the index cannot.
#[test]
fn can_change_files_when_called_should_count_commits_and_leave_out_what_only_moves_the_branch() {
    // Arrange
    let reset = |mode| GitOperation::ResetBranch { commit: "abc123".to_owned(), mode };
    let cases = [
        (GitOperation::CheckoutBranch { branch: "topic".to_owned() }, true),
        (GitOperation::Commit { message: "message".to_owned(), scope: CommitScope::Staged }, true),
        (reset(ResetMode::DeleteChanges), true),
        (reset(ResetMode::KeepChanges), false),
        (GitOperation::Stage { paths: Vec::new() }, false),
        (GitOperation::Fetch { remote: "origin".to_owned() }, false),
    ];

    for (operation, expected) in cases {
        // Act
        let can_change = operation.can_change_files(Path::new("work"));

        // Assert
        assert_eq!(can_change, expected, "case: {operation:?}");
    }
}

/// Covers GITBASE-052: open documents look at their files after everything that can write some: also after a stash, a merge and a commit, whose hooks can do
/// so.
#[test]
fn is_followed_by_documents_when_called_should_count_whatever_can_write_files() {
    // Arrange
    let stash = "abc123".to_owned();
    let cases = [
        (GitOperation::Stash { kind: StashKind::All, message: String::new() }, true),
        (GitOperation::ApplyStash { stash: stash.clone(), mode: StashApplyMode::AllUnstaged }, true),
        (GitOperation::PopStash { stash: stash.clone(), mode: StashApplyMode::AllUnstaged }, true),
        (GitOperation::Merge { branch: "topic".to_owned(), is_commit_made: true }, true),
        (GitOperation::Rebase { branch: "topic".to_owned() }, true),
        (GitOperation::Commit { message: "message".to_owned(), scope: CommitScope::Staged }, true),
        (GitOperation::ResetBranch { commit: "abc123".to_owned(), mode: ResetMode::KeepChanges }, true),
        (GitOperation::DropStash { stash }, false),
        (GitOperation::Stage { paths: Vec::new() }, false),
        (GitOperation::Fetch { remote: "origin".to_owned() }, false),
    ];

    for (operation, expected) in cases {
        // Act
        let is_followed = operation.is_followed_by_documents(Path::new("work"));

        // Assert
        assert_eq!(is_followed, expected, "case: {operation:?}");
    }
}

/// Covers MCPOPTIONS-061: an operation that changes files of the work tree counts for the project files among them, for every file when nobody knows which ones
/// it changes, and one that leaves the work tree alone does not count.
#[test]
fn work_tree_change_when_called_should_name_what_a_build_would_read() {
    // Arrange
    let path = |name: &str| RepositoryPath::from_bytes(name.as_bytes().to_vec());
    let new_branch = |is_checked_out| GitOperation::CreateBranch {
        name: "topic".to_owned(),
        base: BranchReference::Local("main".to_owned()),
        is_checked_out,
        tracks_remote: false,
    };
    let cases = [
        (GitOperation::UndoChanges { restore: vec![path("App.csproj")], delete: Vec::new() }, true),
        (GitOperation::UndoChanges { restore: vec![path("readme.md")], delete: Vec::new() }, false),
        (GitOperation::CheckoutBranch { branch: "topic".to_owned() }, true),
        (new_branch(true), true),
        (new_branch(false), false),
        (GitOperation::Stage { paths: vec![path("App.csproj")] }, false),
        (GitOperation::Fetch { remote: "origin".to_owned() }, false),
    ];

    for (operation, is_noted) in cases {
        // Act
        let change = operation.work_tree_change(Path::new("work"));

        // Assert
        let gate = EvaluationGate::default();
        let _writing = gate.begin_writing(change.unwrap_or_else(|| AgentChange::of_files([])));
        assert_eq!(gate.decide(EvaluationCause::Rustide, EvaluationWork::Build).is_err(), is_noted, "case: {operation:?}");
    }
}
