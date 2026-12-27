//! Integration tests for the operations of the Git Repository window on a real repository: checkout of a commit, revert, reset, cherry-pick, squash, tags,
//! upstream and undo (GITHISTORY-060 to GITHISTORY-064, GITBRANCH-033).

#![expect(clippy::expect_used, reason = "the tests run the installed Git in a temporary repository; a Git that cannot be run or prepared must fail the test")]

use std::fs;

use rustide_git::{GitOperation, HistoryRequest, OperationOutcome, RepositoryReader as _, ResetMode, fixtures::TestRepository};

use crate::{branches_support::repository_with_remote, git_operations::run, reading::snapshot};

/// Makes an operation out of the commits of a repository, the oldest first.
type OperationOn = fn(Vec<String>) -> GitOperation;

/// Returns whether `outcome` succeeded, with the commit it names.
#[expect(clippy::option_option, reason = "the outer Option says whether it succeeded, the inner the commit that was made, which some operations do not make")]
fn succeeded(outcome: Option<OperationOutcome>) -> Option<Option<String>> {
    match outcome {
        Some(OperationOutcome::Succeeded { commit }) => Some(commit),
        _ => None,
    }
}

/// Returns the files of a commit in `repository`.
fn files_of(repository: &TestRepository, commit: &str) -> Vec<String> {
    repository.git(["ls-tree", "-r", "--name-only", commit]).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

/// Returns a repository with the commits `start`, then `one` changing `a.txt`, then `two` adding `b.txt`, then `three` deleting `a.txt`.
fn history_repository() -> TestRepository {
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("start.txt", "start\n").expect("the first commit");
    repository.write("a.txt", "one\n").expect("the file is written");
    repository.git(["add", "--all"]).expect("the file is staged");
    repository.git(["commit", "--quiet", "--message", "one"]).expect("the second commit");
    repository.commit_file("b.txt", "two\n").expect("the third commit");
    repository.git(["rm", "--quiet", "a.txt"]).expect("the file is removed");
    repository.git(["commit", "--quiet", "--message", "three"]).expect("the fourth commit");
    repository
}

/// Returns the commit ids oldest first, with their subjects.
fn history_of(repository: &TestRepository) -> Vec<String> {
    repository.git(["log", "--format=%s", "--reverse"]).unwrap_or_default().lines().map(str::to_owned).collect()
}

#[test]
fn checkout_commit_when_called_should_leave_the_repository_without_a_branch() {
    // Arrange
    let repository = history_repository();
    let first = repository.git(["rev-list", "--max-parents=0", "HEAD"]).expect("the root commit");
    let branch = repository.git(["rev-parse", "--abbrev-ref", "HEAD"]).expect("the branch");

    // Act
    let outcome = run(&repository, GitOperation::CheckoutCommit { commit: first.clone() });

    // Assert
    assert_eq!(succeeded(outcome), Some(None), "checking out makes no commit");
    assert_eq!(repository.git(["rev-parse", "HEAD"]).ok().as_deref(), Some(first.as_str()));
    assert_eq!(repository.git(["rev-parse", "--abbrev-ref", "HEAD"]).ok().as_deref(), Some("HEAD"), "the branch before was {branch}");
}

/// Covers GITBASE-104: files that are called like the commits, the references and `HEAD` hide none of them from what Rustide reads by itself.
#[test]
fn readings_when_files_are_called_like_the_commits_should_read_the_commits() {
    // Arrange
    let repository = repository_with_remote();
    let (folder, program) = (repository.folder(), repository.program());
    repository.git(["update-ref", "refs/remotes/origin/main", "origin/topic"]).expect("the server is ahead");
    let [newest, on_server] = ["HEAD", "origin/topic"].map(|name| repository.git(["rev-parse", name]).unwrap_or_default().trim().to_owned());
    let reference = "refs/heads/main".to_owned();
    let range = format!("{newest}..{on_server}");
    for file in ["HEAD", &newest, &on_server, &reference, "refs/remotes/origin/main", &range] {
        repository.write(file, "a file with the name of a commit\n").expect("the file is written");
    }
    let request = HistoryRequest { refs: vec![reference.clone()], first_parent_only: false, skip: 0, count: 10, path: None };

    // Act
    let problems = [
        ("state", snapshot(&repository).err().map(|problem| format!("{problem:?}"))),
        ("history", program.read_history(&folder, &request).err()),
        ("sets", program.read_commit_sets(&folder, &[reference]).err()),
        ("between", program.count_commits_between(&folder, &newest, &on_server).err()),
        ("on no branch", program.count_commits_on_no_branch(&folder).err()),
        ("changed files", program.read_files_changed_since(&folder, Some(&on_server)).err()),
        ("files of the commit", program.read_commit_files(&folder, &on_server).err().map(|problem| format!("{problem:?}"))),
    ];

    // Assert
    let failed: Vec<&(&str, Option<String>)> = problems.iter().filter(|(_, problem)| problem.is_some()).collect();
    assert!(failed.is_empty(), "{failed:?}");
}

/// Covers GITHISTORY-060 to GITHISTORY-062 and GITBASE-104: files that are called like the commits, and one that is called like the newest, hide none of them.
#[test]
fn operations_when_files_are_called_like_the_commits_should_take_the_commits() {
    let cases: [(&str, OperationOn); 5] = [
        ("checkout", |mut commits| GitOperation::CheckoutCommit { commit: commits.remove(1) }),
        ("revert", |mut commits| GitOperation::RevertCommit { commit: commits.remove(2) }),
        ("keep", |mut commits| GitOperation::ResetBranch { commit: commits.remove(1), mode: ResetMode::KeepChanges }),
        ("delete", |mut commits| GitOperation::ResetBranch { commit: commits.remove(1), mode: ResetMode::DeleteChanges }),
        ("squash", |commits| GitOperation::SquashCommits { commits: commits.into_iter().skip(2).collect(), message: "joined".to_owned() }),
    ];
    for (name, operation) in cases {
        // Arrange
        let repository = history_repository();
        let commits: Vec<String> = repository.git(["rev-list", "--reverse", "HEAD"]).expect("the commits").lines().map(str::to_owned).collect();
        for file in commits.iter().map(String::as_str).chain(["HEAD"]) {
            repository.write(file, "a file with the name of a commit\n").expect("the file is written");
        }

        // Act
        let outcome = run(&repository, operation(commits));

        // Assert
        assert!(matches!(outcome, Some(OperationOutcome::Succeeded { .. })), "{name}: {outcome:?}");
    }
}

#[test]
fn revert_commit_when_called_should_make_a_commit_that_undoes_it() {
    // Arrange
    let repository = history_repository();
    let three = repository.git(["rev-parse", "HEAD"]).expect("the commit that deleted a.txt");

    // Act
    let outcome = run(&repository, GitOperation::RevertCommit { commit: three });

    // Assert
    assert!(matches!(&outcome, Some(OperationOutcome::Succeeded { commit: Some(_) })), "the revert succeeds: {outcome:?}");
    let commit = succeeded(outcome).unwrap_or_default().unwrap_or_default();
    assert_ne!(commit, "");
    assert_eq!(history_of(&repository), ["start.txt", "one", "b.txt", "three", "Revert \"three\""]);
    let mut files = files_of(&repository, "HEAD");
    files.sort();
    assert_eq!(files, ["a.txt", "b.txt", "start.txt"], "the deleted file is back");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("one\n"));
}

#[test]
fn revert_commit_when_the_commit_is_a_merge_should_fail_and_change_nothing() {
    // Arrange
    let repository = history_repository();
    repository.git(["checkout", "--quiet", "-b", "side", "HEAD~1"]).expect("a side branch");
    repository.commit_file("side.txt", "side\n").expect("a side commit");
    repository.git(["checkout", "--quiet", "main"]).expect("main is checked out");
    repository.git(["merge", "--quiet", "--no-edit", "side"]).expect("the merge");
    let merge = repository.git(["rev-parse", "HEAD"]).expect("the merge commit");
    let before = history_of(&repository);

    // Act
    let outcome = run(&repository, GitOperation::RevertCommit { commit: merge });

    // Assert
    assert!(matches!(outcome, Some(OperationOutcome::Failed { .. })), "a merge cannot be reverted: {outcome:?}");
    assert_eq!(history_of(&repository), before);
}

#[test]
fn reset_branch_when_keeping_changes_should_move_the_branch_and_leave_the_files() {
    // Arrange
    let repository = history_repository();
    let target = repository.git(["rev-parse", "HEAD~2"]).expect("the commit to reset to");
    repository.write("a.txt", "kept\n").expect("a local change");

    // Act
    let outcome = run(&repository, GitOperation::ResetBranch { commit: target.clone(), mode: ResetMode::KeepChanges });

    // Assert
    assert_eq!(succeeded(outcome).map(|commit| commit.is_some()), Some(true));
    assert_eq!(repository.git(["rev-parse", "HEAD"]).ok().as_deref(), Some(target.as_str()));
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("kept\n"), "the file stays as it was");
    let state = repository.git(["status", "--short"]).expect("the status");
    assert!(state.contains("a.txt") && state.contains("b.txt"), "the changes are kept in the files: {state}");
}

#[test]
fn reset_branch_when_deleting_changes_should_put_the_files_back_to_the_commit() {
    // Arrange
    let repository = history_repository();
    let target = repository.git(["rev-parse", "HEAD~2"]).expect("the commit to reset to");
    repository.write("a.txt", "lost\n").expect("a local change");

    // Act
    let outcome = run(&repository, GitOperation::ResetBranch { commit: target.clone(), mode: ResetMode::DeleteChanges });

    // Assert
    assert!(succeeded(outcome).is_some());
    assert_eq!(repository.git(["rev-parse", "HEAD"]).ok().as_deref(), Some(target.as_str()));
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("one\n"), "the file is back to the commit");
    assert!(!repository.path("b.txt").exists(), "a file added later is gone");
    assert_eq!(repository.git(["status", "--short"]).ok().as_deref().map(str::trim), Some(""), "nothing is left changed");
}

#[test]
fn cherry_pick_commit_when_called_on_another_branch_should_copy_its_change() {
    // Arrange
    let repository = history_repository();
    let three = repository.git(["rev-parse", "HEAD"]).expect("the commit");
    repository.git(["checkout", "--quiet", "-b", "other", "HEAD~2"]).expect("another branch");

    // Act
    let outcome = run(&repository, GitOperation::CherryPickCommit { commit: three });

    // Assert
    let commit = succeeded(outcome).expect("the cherry-pick succeeds").expect("a commit is made");
    assert_eq!(repository.git(["rev-parse", "--short", "HEAD"]).ok().as_deref(), Some(commit.as_str()));
    assert_eq!(history_of(&repository), ["start.txt", "one", "three"]);
    assert!(!repository.path("a.txt").exists(), "the removed file stays removed as the copied commit did");
}

#[test]
fn squash_commits_when_they_end_at_the_newest_should_join_them_into_one_with_the_message() {
    // Arrange
    let repository = history_repository();
    let commits: Vec<String> =
        repository.git(["rev-list", "--reverse", "--max-count=2", "HEAD"]).expect("the last two commits").lines().map(str::to_owned).collect();
    let base = repository.git(["rev-parse", "HEAD~2"]).expect("the commit before them");

    // Act
    let outcome = run(&repository, GitOperation::SquashCommits { commits, message: "two and three".to_owned() });

    // Assert
    assert!(succeeded(outcome).is_some_and(|commit| commit.is_some()));
    assert_eq!(history_of(&repository), ["start.txt", "one", "two and three"]);
    assert_eq!(repository.git(["rev-parse", "HEAD~1"]).ok().as_deref(), Some(base.as_str()));
    let mut files = files_of(&repository, "HEAD");
    files.sort();
    assert_eq!(files, ["b.txt", "start.txt"], "the squashed commit has the changes of both");
}

#[test]
fn squash_commits_when_they_do_not_follow_each_other_should_fail_and_change_nothing() {
    // Arrange
    let repository = history_repository();
    let commits = vec![repository.git(["rev-parse", "HEAD~2"]).expect("the older commit"), repository.git(["rev-parse", "HEAD"]).expect("the newest commit")];
    let before = history_of(&repository);

    // Act
    let outcome = run(&repository, GitOperation::SquashCommits { commits, message: "all".to_owned() });

    // Assert
    assert!(matches!(outcome, Some(OperationOutcome::Failed { .. })), "they do not follow each other: {outcome:?}");
    assert_eq!(history_of(&repository), before);
    assert_eq!(repository.git(["status", "--short"]).ok().as_deref().map(str::trim), Some(""));
}

#[test]
fn new_tag_when_a_message_is_given_should_make_an_annotated_tag_and_otherwise_a_lightweight_one() {
    // Arrange
    let repository = history_repository();
    let older = repository.git(["rev-parse", "HEAD~1"]).expect("the commit to tag");

    // Act
    let annotated = run(&repository, GitOperation::NewTag { tag: "v1.0".to_owned(), commit: older.clone(), message: Some("the first release".to_owned()) });
    let lightweight = run(&repository, GitOperation::NewTag { tag: "v1.1".to_owned(), commit: older.clone(), message: None });
    let invalid = run(&repository, GitOperation::NewTag { tag: "bad name".to_owned(), commit: older.clone(), message: None });

    // Assert
    assert_eq!(succeeded(annotated), Some(None));
    assert_eq!(succeeded(lightweight), Some(None));
    assert!(matches!(invalid, Some(OperationOutcome::Failed { .. })));
    assert_eq!(repository.git(["rev-parse", "v1.0^{commit}"]).ok(), Some(older.clone()));
    assert!(repository.git(["rev-parse", "v1.0^{tag}"]).is_ok(), "v1.0 is an annotated tag");
    assert_eq!(repository.git(["rev-parse", "v1.1"]).ok(), Some(older));
    assert_eq!(repository.git(["tag", "--list", "v1.0"]).ok().as_deref(), Some("v1.0"));
}

#[test]
fn delete_tag_and_push_tag_when_called_should_remove_the_tag_and_put_it_on_the_server() {
    // Arrange
    let repository = history_repository();
    let server = TestRepository::without_repository().expect("a folder for the server");
    let bare = server.root().join("remote.git");
    server.git_in(server.root(), ["init", "--quiet", "--bare", bare.to_string_lossy().as_ref()], b"").expect("the bare repository");
    repository.git(["remote", "add", "origin", bare.to_string_lossy().as_ref()]).expect("the remote is added");
    let head = repository.git(["rev-parse", "HEAD"]).expect("the commit");
    repository.git(["tag", "v2", &head]).expect("a tag");

    // Act
    let pushed = run(&repository, GitOperation::PushTag { tag: "v2".to_owned() });
    let on_server = server.git_in(&bare, ["rev-parse", "refs/tags/v2"], b"").ok();
    let deleted = run(&repository, GitOperation::DeleteTag { tag: "v2".to_owned() });

    // Assert
    assert_eq!(succeeded(pushed), Some(None));
    assert_eq!(succeeded(deleted), Some(None));
    assert_eq!(on_server, Some(head), "the tag reached the server");
    assert_eq!(repository.git(["tag", "--list", "v2"]).ok().as_deref(), Some(""), "the local tag is gone");
    assert!(matches!(run(&repository, GitOperation::DeleteTag { tag: "missing".to_owned() }), Some(OperationOutcome::Failed { .. })));
}

#[test]
fn push_tag_when_there_is_no_server_should_fail() {
    // Arrange
    let repository = history_repository();
    let head = repository.git(["rev-parse", "HEAD"]).expect("the commit");
    repository.git(["tag", "v1", &head]).expect("a tag");

    // Act
    let outcome = run(&repository, GitOperation::PushTag { tag: "v1".to_owned() });

    // Assert
    assert!(matches!(outcome, Some(OperationOutcome::Failed { .. })), "there is no remote: {outcome:?}");
}

#[test]
fn unset_upstream_when_called_should_stop_the_branch_from_following_the_server() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "one\n").expect("a commit");
    let server = TestRepository::without_repository().expect("a folder for the server");
    let bare = server.root().join("remote.git");
    server.git_in(server.root(), ["init", "--quiet", "--bare", bare.to_string_lossy().as_ref()], b"").expect("the bare repository");
    repository.git(["remote", "add", "origin", bare.to_string_lossy().as_ref()]).expect("the remote is added");
    repository.git(["push", "--quiet", "--set-upstream", "origin", "main"]).expect("the branch is pushed");
    assert!(repository.git(["rev-parse", "--abbrev-ref", "main@{upstream}"]).is_ok(), "the branch follows the server");

    // Act
    let outcome = run(&repository, GitOperation::UnsetUpstream { branch: "main".to_owned() });

    // Assert
    assert_eq!(succeeded(outcome), Some(None));
    assert!(repository.git(["rev-parse", "--abbrev-ref", "main@{upstream}"]).is_err(), "the branch follows nothing now");
}

#[test]
fn amend_message_when_the_commit_is_the_newest_should_replace_only_the_message() {
    // Arrange
    let repository = history_repository();
    let head = repository.git(["rev-parse", "HEAD"]).expect("the newest commit");
    let tree = repository.git(["rev-parse", "HEAD^{tree}"]).expect("its tree");
    let parent = repository.git(["rev-parse", "HEAD~1"]).expect("its parent");

    // Act
    let outcome = run(&repository, GitOperation::AmendMessage { commit: head.clone(), message: "the new message".to_owned() });

    // Assert
    assert!(succeeded(outcome).is_some_and(|commit| commit.is_some()));
    assert_eq!(repository.git(["log", "-1", "--format=%s"]).ok().as_deref(), Some("the new message"));
    assert_eq!(repository.git(["rev-parse", "HEAD^{tree}"]).ok().as_deref(), Some(tree.as_str()), "the files are the same");
    assert_eq!(repository.git(["rev-parse", "HEAD~1"]).ok().as_deref(), Some(parent.as_str()));
    assert_ne!(repository.git(["rev-parse", "HEAD"]).ok(), Some(head));
}

#[test]
fn amend_message_when_the_commit_is_not_the_newest_should_fail() {
    // Arrange
    let repository = history_repository();
    let older = repository.git(["rev-parse", "HEAD~1"]).expect("an older commit");
    let head = repository.git(["rev-parse", "HEAD"]).expect("the newest commit");

    // Act
    let outcome = run(&repository, GitOperation::AmendMessage { commit: older, message: "cannot".to_owned() });

    // Assert
    assert!(matches!(outcome, Some(OperationOutcome::Failed { .. })));
    assert_eq!(repository.git(["rev-parse", "HEAD"]).ok(), Some(head));
}

#[test]
fn undo_branch_change_when_called_should_move_the_branch_back_and_keep_the_files() {
    // Arrange
    let repository = history_repository();
    let old_head = repository.git(["rev-parse", "HEAD"]).expect("the old head");
    let target = repository.git(["rev-parse", "HEAD~2"]).expect("the commit to reset to");
    run(&repository, GitOperation::ResetBranch { commit: target, mode: ResetMode::KeepChanges });
    assert_ne!(repository.git(["rev-parse", "HEAD"]).ok(), Some(old_head.clone()));

    // Act
    let outcome = run(&repository, GitOperation::UndoBranchChange { commit: old_head.clone() });

    // Assert
    assert!(succeeded(outcome).is_some_and(|commit| commit.is_some()));
    assert_eq!(repository.git(["rev-parse", "HEAD"]).ok(), Some(old_head));
    assert!(repository.path("b.txt").exists(), "the file stays on disk");
}
