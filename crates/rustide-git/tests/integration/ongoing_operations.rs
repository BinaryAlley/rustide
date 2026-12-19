//! Integration tests for [`rustide_git::GitProgram`]: merges, rebases, cherry-picks and reverts that are not finished (GITCONFLICT-001).

use std::io;

use rustide_git::{ChangeKind, ChangeSection, ConflictKind, OngoingOperation, OngoingOperationKind, OperationStep, fixtures::TestRepository};

use crate::reading::{file, files, snapshot};

/// Makes a repository with the branches `main` and `topic`, which is checked out. Both changed `both.txt`; `topic` then deleted `mine.txt`, which `main`
/// changed, and `main` deleted `theirs.txt`, which `topic` changed. `topic` has three commits, and the second is the one that collides.
///
/// # Errors
///
/// Returns what failed.
fn diverged_repository() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    for name in ["both.txt", "mine.txt"] {
        repository.write(name, "start\n")?;
    }
    repository.commit_file("theirs.txt", "start\n")?;
    repository.git(["branch", "topic"])?;
    repository.git(["rm", "--quiet", "theirs.txt"])?;
    repository.write("mine.txt", "main\n")?;
    repository.commit_file("both.txt", "main\n")?;
    repository.git(["checkout", "--quiet", "topic"])?;
    repository.commit_file("first.txt", "first\n")?;
    repository.git(["rm", "--quiet", "mine.txt"])?;
    repository.write("theirs.txt", "topic\n")?;
    repository.commit_file("both.txt", "topic\n")?;
    repository.commit_file("last.txt", "last\n")?;
    Ok(repository)
}

/// Runs Git with `arguments`, which must stop at a conflict.
fn stop_at_conflict(repository: &TestRepository, arguments: &[&str]) {
    let outcome = repository.git(arguments);
    assert!(outcome.as_ref().is_err_and(|error| error.to_string().contains("CONFLICT")), "git {arguments:?} did not stop at a conflict: {outcome:?}");
}

/// Returns the short id of `commit`, as Git abbreviates it.
///
/// # Errors
///
/// Returns what failed.
fn short_id(repository: &TestRepository, commit: &str) -> io::Result<String> {
    repository.git(["rev-parse", "--short", commit])
}

/// Covers GITCONFLICT-001, GITCONFLICT-011 and GITCONFLICT-023. The user's own side is the same in all three, though Git's "ours" and "theirs" change places in
/// a rebase, so the files in conflict are of the same kinds.
#[test]
fn start_read_when_branches_collide_should_keep_the_users_own_commits_as_the_current_side() {
    // Arrange
    let second = Some(OperationStep { number: 2, count: 3 });
    let cases: [(&[&str], OngoingOperationKind, Option<OperationStep>); 3] = [
        (&["merge", "main"], OngoingOperationKind::Merge, None),
        (&["rebase", "--merge", "main"], OngoingOperationKind::Rebase, second),
        (&["rebase", "--apply", "main"], OngoingOperationKind::Rebase, second),
    ];

    for (arguments, kind, step) in cases {
        let repository = diverged_repository().expect("git works");
        stop_at_conflict(&repository, arguments);

        // Act
        let snapshot = snapshot(&repository).expect("the repository can be read");

        // Assert
        let expected = OngoingOperation { kind, step, current: "topic".to_owned(), incoming: "main".to_owned() };
        assert_eq!(snapshot.ongoing_operation, Some(expected), "case: {arguments:?}");
        let conflicts: Vec<_> = files(&snapshot).into_iter().filter(|(_, _, section, _)| *section == ChangeSection::Unmerged).collect();
        let conflict = |path, conflict_kind| file(path, ChangeSection::Unmerged, ChangeKind::InConflict(conflict_kind));
        assert_eq!(
            conflicts,
            [
                conflict("both.txt", ConflictKind::BothModified),
                conflict("mine.txt", ConflictKind::DeletedByCurrent),
                conflict("theirs.txt", ConflictKind::DeletedByIncoming),
            ],
            "case: {arguments:?}"
        );
    }
}

/// Covers GITCONFLICT-001: the other side of these is a single commit.
#[test]
fn start_read_when_a_commit_is_picked_or_reverted_should_name_it_by_its_short_id() {
    // Arrange
    let cases = [("cherry-pick", "main", OngoingOperationKind::CherryPick), ("revert", "topic~3", OngoingOperationKind::Revert)];

    for (command, revision, kind) in cases {
        let repository = diverged_repository().expect("git works");
        repository.commit_file("first.txt", "changed since\n").expect("git works");
        let commit = short_id(&repository, revision).expect("the commit is there");
        stop_at_conflict(&repository, &[command, &commit]);

        // Act
        let snapshot = snapshot(&repository).expect("the repository can be read");

        // Assert
        let expected = OngoingOperation { kind, step: None, current: "topic".to_owned(), incoming: commit };
        assert_eq!(snapshot.ongoing_operation, Some(expected), "case: {command}");
    }
}

/// Covers GITCONFLICT-002 and GITCONFLICT-025: with all conflicts solved, the merge is still in progress.
#[test]
fn start_read_when_all_conflicts_are_solved_should_still_show_the_merge() {
    // Arrange
    let repository = diverged_repository().expect("git works");
    stop_at_conflict(&repository, &["merge", "main"]);
    repository.git(["add", "--all"]).expect("git works");

    // Act
    let unfinished = snapshot(&repository).expect("the repository can be read");
    repository.git(["commit", "--quiet", "--no-edit"]).expect("git works");
    let finished = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(unfinished.ongoing_operation.map(|operation| operation.kind), Some(OngoingOperationKind::Merge));
    assert!(unfinished.files.iter().all(|changed| changed.section != ChangeSection::Unmerged), "{:?}", unfinished.files);
    assert_eq!(finished.ongoing_operation, None);
}

/// Covers GITCONFLICT-001 for sides that have no branch.
#[test]
fn start_read_when_no_branch_is_at_a_side_should_name_it_by_its_short_id() {
    // Arrange
    let repository = diverged_repository().expect("git works");
    repository.git(["checkout", "--quiet", "--detach"]).expect("git works");
    repository.git(["branch", "--quiet", "--delete", "--force", "topic"]).expect("git works");
    repository.git(["tag", "release", "main"]).expect("git works");
    repository.git(["branch", "--quiet", "--delete", "--force", "main"]).expect("git works");
    let (current, incoming) = (short_id(&repository, "HEAD").expect("the commit is there"), short_id(&repository, "release").expect("the commit is there"));
    stop_at_conflict(&repository, &["rebase", "release"]);

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    let operation = snapshot.ongoing_operation.expect("a rebase is in progress");
    assert_eq!((operation.current, operation.incoming), (current, incoming));
}

/// Covers GITCONFLICT-025: the message that Git prepared is read without Git's own remarks, whatever character they begin with, and only while it is needed.
#[test]
fn start_read_when_git_prepared_a_message_should_return_it_without_comments() {
    // Arrange
    let cases = [(None, "merge", "Merge branch 'main' into topic"), (Some(";"), "merge", "Merge branch 'main' into topic"), (None, "cherry-pick", "both.txt")];

    for (comment_character, command, expected) in cases {
        let repository = diverged_repository().expect("git works");
        if let Some(character) = comment_character {
            repository.git(["config", "core.commentChar", character]).expect("git works");
        }
        let before = snapshot(&repository).expect("the repository can be read");
        stop_at_conflict(&repository, &[command, "main"]);

        // Act
        let during = snapshot(&repository).expect("the repository can be read");

        // Assert
        assert_eq!(before.prepared_message, None, "case: {command} {comment_character:?}");
        assert_eq!(during.prepared_message.as_deref(), Some(expected), "case: {command} {comment_character:?}");
    }
}
