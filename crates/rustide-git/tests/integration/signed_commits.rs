//! Hostile-input tests for commits with a signature: Git can be set up to have a program check each one that it lists (`log.showSignature`). Rustide shows no
//! signatures, so its reading starts that program for nobody (specs/git/shared-behavior.md, GITBASE-097 with GITBASE-103). The program only leaves a file
//! beside the repository.

use std::io;

use rustide_git::{HistoryRequest, RepositoryPath, RepositoryReader as _, fixtures::TestRepository};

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

/// Covers GITBASE-097 for everything that Rustide reads: whatever program the configuration names, none of the ways to read starts it, with a signed commit and
/// with attributes that name a way to show differences. Filters are left out, which Git needs to compare files.
#[test]
fn reading_when_the_configuration_names_programs_everywhere_should_start_none() {
    // Arrange
    let repository = repository_with_a_signed_commit().expect("git works");
    let settings = ["core.fsmonitor", "core.pager", "core.editor", "core.askPass", "core.sshCommand", "core.alternateRefsCommand", "credential.helper"];
    let more = ["diff.external", "diff.custom.command", "diff.custom.textconv", "gpg.openpgp.program", "gpg.ssh.program", "gpg.x509.program"];
    let last = ["gpg.ssh.defaultKeyCommand", "interactive.diffFilter", "pager.log", "pager.show", "pager.diff", "sequence.editor", "trailer.note.command"];
    let program = repository.path("tools/check.sh").to_string_lossy().replace('\\', "/");
    repository.write(".gitattributes", "*.txt diff=custom\n").expect("the folder is writable");
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    for name in settings.into_iter().chain(more).chain(last) {
        repository.git(["config", name, &program]).expect("git works");
    }
    let _was_started_by_the_setup = was_started(&repository);
    let (git, folder) = (repository.program(), repository.folder());
    let path = RepositoryPath::from_text("a.txt").expect("the path is valid");
    let request = HistoryRequest { refs: vec!["HEAD".to_owned()], first_parent_only: false, skip: 0, count: 10, path: Some(path.clone()) };
    let ways: [(&str, &dyn Fn() -> bool); 10] = [
        ("start_read", &|| snapshot(&repository).is_ok()),
        ("start_branch_read", &|| git.start_branch_read(&folder).result.recv_blocking().is_ok()),
        ("read_committed_file", &|| git.read_committed_file(&folder, "HEAD", &path).is_some()),
        ("read_commit_files", &|| git.read_commit_files(&folder, "HEAD").is_ok()),
        ("read_configuration", &|| git.read_configuration(&folder).is_ok()),
        ("read_refs", &|| git.read_refs(&folder).is_ok()),
        ("read_history", &|| git.read_history(&folder, &request).is_ok()),
        ("read_commit_sets", &|| git.read_commit_sets(&folder, &["HEAD".to_owned()]).is_ok()),
        ("count_commits_between", &|| git.count_commits_between(&folder, "HEAD~1", "HEAD").is_ok()),
        ("read_files_changed_since", &|| git.read_files_changed_since(&folder, Some("HEAD~1")).is_ok()),
    ];

    for (name, read) in ways {
        // Act
        let is_read = read();

        // Assert
        assert!(!was_started(&repository), "{name} started a program");
        assert!(is_read, "{name} read nothing");
    }
}
