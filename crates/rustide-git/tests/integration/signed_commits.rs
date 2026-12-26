//! Hostile-input tests for commits with a signature: Git can be set up to have a program check each one that it lists (`log.showSignature`). Rustide shows no
//! signatures, so its reading starts that program for nobody (specs/git/shared-behavior.md, GITBASE-097 with GITBASE-103). The program only leaves a file
//! beside the repository.

use std::io;

use rustide_git::{HistoryRequest, RepositoryReader as _, fixtures::TestRepository};

use crate::{
    reading::snapshot,
    untrusted_repository::{make_executable, marker_path, was_started},
};

/// The first line of the message of the signed commit.
const SUBJECT: &str = "signed";

/// Makes a repository whose last commit has a signature, and whose configuration has Git show signatures and names a script of the work tree for checking them.
///
/// # Errors
///
/// Returns what failed.
fn repository_with_a_signed_commit() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    repository.write("tools/check.sh", &format!("#!/bin/sh\ntouch '{}'\n", marker_path(&repository)))?;
    make_executable(&repository.path("tools/check.sh"));
    repository.commit_file("a.txt", "a\n")?;
    let (tree, parent) = (repository.git(["rev-parse", "HEAD^{tree}"])?, repository.git(["rev-parse", "HEAD"])?);
    let person = "Ada <ada@example.com> 1700000000 +0000";
    let signature = "gpgsig -----BEGIN PGP SIGNATURE-----\n \n no real signature\n -----END PGP SIGNATURE-----";
    let commit = format!("tree {tree}\nparent {parent}\nauthor {person}\ncommitter {person}\n{signature}\n\n{SUBJECT}\n");
    let id = repository.git_in(&repository.folder(), ["hash-object", "-t", "commit", "-w", "--stdin"], commit.as_bytes())?;
    repository.git(["reset", "--quiet", "--soft", &id])?;
    let program = repository.path("tools/check.sh").to_string_lossy().replace('\\', "/");
    repository.git(["config", "gpg.program", &program])?;
    repository.git(["config", "log.showSignature", "true"])?;
    Ok(repository)
}

/// Git itself runs the program here, or the tests below would show nothing.
#[test]
fn git_log_when_signatures_are_shown_should_run_the_program_that_checks_them() {
    // Arrange
    let repository = repository_with_a_signed_commit().expect("git works");
    let was_started_before = was_started(&repository);

    // Act
    let listed = repository.git(["log", "-1", "--format=%s"]);

    // Assert
    assert!(!was_started_before, "the setup started the program");
    assert!(was_started(&repository), "Git did not run the program: {listed:?}");
}

/// Covers GITBASE-097 and GITBASE-103, "Which programs": the history, which an agent may open without a permission, is read without the program.
#[test]
fn read_history_when_signatures_are_shown_should_start_no_program() {
    // Arrange
    let repository = repository_with_a_signed_commit().expect("git works");
    let request = HistoryRequest { refs: vec!["HEAD".to_owned()], first_parent_only: false, skip: 0, count: 10, path: None };

    // Act
    let reading = repository.program().read_history(&repository.folder(), &request);

    // Assert
    assert!(!was_started(&repository), "reading the history started the program");
    assert_eq!(reading.map(|history| history.commits.len()), Ok(2));
}

/// Covers GITBASE-097 for the state of the repository, which has the last commit in it.
#[test]
fn start_read_when_signatures_are_shown_should_start_no_program() {
    // Arrange
    let repository = repository_with_a_signed_commit().expect("git works");

    // Act
    let snapshot = snapshot(&repository);

    // Assert
    assert!(!was_started(&repository), "reading the repository started the program");
    assert!(snapshot.is_ok(), "{snapshot:?}");
}
