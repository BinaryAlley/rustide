//! Hostile-input tests for commits whose date Git cannot write, which any program can make and a server can bring (GITBASE-097, GITHISTORY-036).

use std::{io, iter, time::UNIX_EPOCH};

use rustide_git::{AnnotationRequest, BranchListing, HistoryRequest, RepositoryPath, RepositoryReader as _, fixtures::TestRepository};

use crate::reading::snapshot;

/// Makes a repository with an ordinary commit on `main`, and one on the branch `strange` whose author and committer have `date` behind their address, which
/// need not be what Git takes for a date.
///
/// # Errors
///
/// Returns what failed.
fn repository_with_date(date: &str) -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    repository.commit_file("a.txt", "a\n")?;
    let (tree, parent) = (repository.git(["rev-parse", "HEAD^{tree}"])?, repository.git(["rev-parse", "HEAD"])?);
    let person = format!("Ada <ada@example.invalid>{date}");
    let commit = format!("tree {}\nparent {}\nauthor {person}\ncommitter {person}\n\nstrange\n", tree.trim(), parent.trim());
    let id = repository.git_in(&repository.folder(), ["hash-object", "-t", "commit", "-w", "--stdin", "--literally"], commit.as_bytes())?;
    repository.git(["update-ref", "refs/heads/strange", id.trim()])?;
    Ok(repository)
}

/// The dates, each with what is wrong with it.
const DATES: [(&str, &str); 4] =
    [("before 1970", " -5 +0000"), ("beyond every calendar", " 9223372036854775807 +0000"), ("no number", " none +0000"), ("missing", "")];

/// Covers GITBASE-097: such a commit makes neither the state of the repository nor its branches unreadable.
#[test]
fn start_read_when_a_commit_has_a_date_that_git_cannot_write_should_read_the_repository() {
    for (case, date) in DATES {
        // Arrange
        let repository = repository_with_date(date).expect("git works");

        // Act
        let read = snapshot(&repository);
        let branches = repository.program().start_branch_read(&repository.folder()).result.recv_blocking();

        // Assert
        assert!(read.is_ok(), "{case}: {read:?}");
        let Ok(BranchListing::Ready(listed)) = branches else { panic!("{case}: {branches:?}") };
        assert_eq!(listed.branches.len(), 2, "{case}: {listed:?}");
    }
}

/// Covers GITHISTORY-036 and GITBASE-097: the history has such a commit without a date, and the others with theirs.
#[test]
fn read_history_when_a_commit_has_a_date_that_git_cannot_write_should_leave_out_its_date_alone() {
    for (case, date) in DATES {
        // Arrange
        let repository = repository_with_date(date).expect("git works");
        let request = HistoryRequest { refs: vec!["refs/heads/strange".to_owned()], first_parent_only: false, skip: 0, count: 10, path: None };

        // Act
        let reading = repository.program().read_history(&repository.folder(), &request).expect("the history can be read");

        // Assert
        let dates: Vec<(&str, bool)> = reading.commits.iter().map(|commit| (commit.author_date.as_str(), commit.committer_date.is_empty())).collect();
        let [(strange, is_committer_empty), (ordinary, _)] = dates.as_slice() else { panic!("{case}: {dates:?}") };
        assert_eq!((*strange, *is_committer_empty), ("", true), "{case}");
        assert!(ordinary.len() == "2026-12-21 10:00".len() && ordinary.contains(':'), "{case}: {ordinary}");
        let refs = repository.program().read_refs(&repository.folder());
        assert!(refs.is_ok(), "{case}: {refs:?}");
    }
}

/// Covers GITBASE-097 and GITSTASH-002: a stash with such a date has none, and the other stashes stay with theirs.
#[test]
fn start_read_when_a_stash_has_a_date_that_git_cannot_write_should_leave_out_its_date_alone() {
    for (case, date) in DATES {
        // Arrange
        let repository = TestRepository::new().expect("git works");
        repository.commit_file("a.txt", "a\n").expect("git works");
        repository.write("a.txt", "b\n").expect("the file can be written");
        repository.git(["stash", "push", "--quiet", "--message", "ordinary"]).expect("git works");
        let [tree, head] = ["HEAD^{tree}", "HEAD"].map(|name| repository.git(["rev-parse", name]).expect("git works").trim().to_owned());
        let person = format!("Ada <ada@example.invalid>{date}");
        let commit = format!("tree {tree}\nparent {head}\nparent {head}\nauthor {person}\ncommitter {person}\n\nOn main: strange\n");
        let id = repository.git_in(&repository.folder(), ["hash-object", "-t", "commit", "-w", "--stdin", "--literally"], commit.as_bytes());
        repository.git(["stash", "store", "--message", "On main: strange", id.expect("git works").trim()]).expect("git works");

        // Act
        let read = snapshot(&repository).expect("the repository is read");

        // Assert
        let stashes: Vec<_> = read.stashes.iter().map(|stash| (stash.message.as_str(), stash.place.as_str(), stash.date.is_empty())).collect();
        assert_eq!(stashes, [("strange", "stash@{0}", true), ("ordinary", "stash@{1}", false)], "{case}");
        let ordinary = read.stashes.last().expect("the ordinary stash");
        assert!(ordinary.timestamp > 0 && ordinary.date.len() == "2026-12-21 09:29:03 +0200".len(), "{case}: {ordinary:?}");
    }
}

/// Covers GITBASE-097 and GITLINK-040: the notes of who changed a line have no date for such a commit either, and those of the others stay with theirs, also
/// one at the first second that Git can count.
#[test]
fn start_annotation_read_when_a_commit_has_a_date_that_git_cannot_write_should_leave_out_its_date_alone() {
    let first_second = [("the first second of 1970", " 0 +0000", Some(0))];
    for (case, date, expected) in DATES.map(|(case, date)| (case, date, None)).into_iter().chain(first_second) {
        // Arrange
        let repository = TestRepository::new().expect("git works");
        repository.commit_file("a.txt", "a\n").expect("git works");
        repository.write("a.txt", "a\nstrange\n").expect("the file can be written");
        repository.git(["add", "--all"]).expect("git works");
        let [tree, parent] = [["write-tree"].as_slice(), &["rev-parse", "HEAD"]].map(|arguments| repository.git(arguments).expect("git works"));
        let person = format!("Ada <ada@example.invalid>{date}");
        let commit = format!("tree {}\nparent {}\nauthor {person}\ncommitter {person}\n\nstrange\n", tree.trim(), parent.trim());
        let id = repository.git_in(&repository.folder(), ["hash-object", "-t", "commit", "-w", "--stdin", "--literally"], commit.as_bytes());
        let request = AnnotationRequest {
            commit: id.expect("git works").trim().to_owned(),
            path: RepositoryPath::from_bytes(b"a.txt".to_vec()),
            line_count: 2,
            first_lines: None,
        };

        // Act
        let running = repository.program().start_annotation_read(&repository.folder(), request);
        let told: Result<Vec<_>, _> = iter::from_fn(|| running.found.recv_blocking().ok()).collect();

        // Assert
        let mut lines = told.expect("Git tells of every line");
        lines.sort_by_key(|annotated| annotated.lines.start);
        let dates: Vec<_> =
            lines.iter().map(|line| line.commit.author_date.and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map(|since| since.as_secs())).collect();
        let [Some(ordinary), strange] = dates.as_slice() else { panic!("{case}: {dates:?}") };
        assert!(*ordinary > 0, "{case}: {ordinary}");
        assert_eq!(*strange, expected, "{case}");
    }
}
