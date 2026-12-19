//! Integration tests for [`rustide_git::GitProgram`]: the branch, the commit and how far the server is away.

use std::io;

use rustide_git::{ChangeKind, ChangeSection, CommitCounts, FollowedBranch, fixtures::TestRepository};

use crate::reading::{file, files, snapshot};

/// Makes a repository on the branch `main` with one commit, which it has pushed to a repository next to it, its remote `origin`.
///
/// # Errors
///
/// Returns what failed.
fn repository_with_remote() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    repository.commit_file("a.txt", "a")?;
    repository.git(["clone", "--quiet", "--bare", ".", "../server.git"])?;
    repository.git(["remote", "add", "origin", "../server.git"])?;
    repository.git(["push", "--quiet", "--set-upstream", "origin", "main"])?;
    Ok(repository)
}

/// Returns the branch on the server with this name, which is still there.
fn followed(name: &str) -> FollowedBranch {
    FollowedBranch { name: name.to_owned(), is_gone: false }
}

/// Covers the edge case of a repository without a commit.
#[test]
fn start_read_when_there_is_no_commit_should_name_the_branch_and_list_all_files_as_new() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("a.txt", "a").expect("the folder is writable");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!((snapshot.branch.as_deref(), snapshot.commit.as_deref()), (Some("main"), None));
    assert_eq!((&snapshot.followed_branch, snapshot.commit_counts), (&None, None));
    assert_eq!(files(&snapshot), [file("a.txt", ChangeSection::Changes, ChangeKind::Added)]);
}

/// Covers GITBASE-010 when a commit is checked out instead of a branch.
#[test]
fn start_read_when_no_branch_is_checked_out_should_return_the_commit() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a").expect("git works");
    repository.git(["checkout", "--quiet", "--detach"]).expect("git works");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!((snapshot.branch, snapshot.commit), (None, Some(commit)));
}

/// Covers GITCHANGES-022.
#[test]
fn start_read_when_the_branch_follows_one_on_the_server_should_count_the_commits_between_them() {
    // Arrange
    let repository = repository_with_remote().expect("git works");
    for name in ["server 1", "server 2", "server 3"] {
        repository.commit_file(name, name).expect("git works");
    }
    repository.git(["push", "--quiet"]).expect("git works");
    repository.git(["reset", "--quiet", "--hard", "HEAD~3"]).expect("git works");
    for name in ["mine 1", "mine 2"] {
        repository.commit_file(name, name).expect("git works");
    }

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(snapshot.followed_branch, Some(followed("origin/main")));
    assert_eq!(snapshot.commit_counts, Some(CommitCounts { outgoing: 2, incoming: 3 }));
}

/// Covers GITCHANGES-022: without a branch to compare with, outgoing are the commits that are on no server branch.
#[test]
fn start_read_when_the_branch_follows_none_should_count_the_commits_that_are_on_no_server_branch() {
    // Arrange
    let repository = repository_with_remote().expect("git works");
    repository.git(["checkout", "--quiet", "-b", "feature/cart"]).expect("git works");
    repository.commit_file("b.txt", "b").expect("git works");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(snapshot.branch.as_deref(), Some("feature/cart"));
    assert_eq!(snapshot.followed_branch, None);
    assert_eq!(snapshot.commit_counts, Some(CommitCounts { outgoing: 1, incoming: 0 }));
}

/// Covers the edge case of a branch that was deleted on the server: it counts as one that follows none.
#[test]
fn start_read_when_the_followed_branch_is_gone_should_say_so_and_count_as_for_none() {
    // Arrange
    let repository = repository_with_remote().expect("git works");
    repository.git(["checkout", "--quiet", "-b", "feature/cart"]).expect("git works");
    repository.commit_file("b.txt", "b").expect("git works");
    repository.git(["push", "--quiet", "--set-upstream", "origin", "feature/cart"]).expect("git works");
    repository.git(["push", "--quiet", "origin", ":feature/cart"]).expect("git works");
    repository.commit_file("c.txt", "c").expect("git works");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(snapshot.followed_branch, Some(FollowedBranch { name: "origin/feature/cart".to_owned(), is_gone: true }));
    assert_eq!(snapshot.commit_counts, Some(CommitCounts { outgoing: 2, incoming: 0 }));
}

/// Covers GITCHANGES-022: without remotes there is nothing to count.
#[test]
fn start_read_when_there_are_no_remotes_should_count_nothing() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a").expect("git works");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!((snapshot.followed_branch, snapshot.commit_counts), (None, None));
}
