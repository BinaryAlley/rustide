//! Integration tests for what Git commands do about the temporary files that a save leaves when it is cut off (GITBASE-099).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_commands::CommandOutcome;
use rustide_git::{ChangeKind, ChangeSection, CommitScope, GitOperation, OperationOutcome, RepositoryPath, fixtures::TestRepository};
use rustide_platform::fixtures::{SaveStep, start_whole_file};

use crate::{
    git_operations::{commit, failure, repository_with, run},
    git_shell::{GitShell, PAUSE},
    reading::{file, files, snapshot},
};

/// What the temporary files hold, which can be the only copy of it.
const TEXT: &str = "what the user wrote";

/// Saves [`TEXT`] to new files in `repository` and in its folder `sub`, with short names and with names of 200 characters, is cut off each time, and returns
/// where the temporary files are.
///
/// # Errors
///
/// Returns why a save could not come that far.
fn leave_temporary_files(repository: &TestRepository) -> io::Result<Vec<PathBuf>> {
    let long_name = format!("{}.txt", "n".repeat(196));
    fs::create_dir_all(repository.path("sub"))?;
    let mut left = Vec::new();
    for name in ["notes.txt".to_owned(), "sub/notes.txt".to_owned(), long_name.clone(), format!("sub/{long_name}")] {
        for step in [SaveStep::PartlyWritten, SaveStep::Written, SaveStep::MarkedComplete] {
            left.push(start_whole_file(&repository.path(&name), TEXT.as_bytes(), step)?.temporary_path().to_path_buf());
        }
    }
    Ok(left)
}

/// Returns the content of each file of `paths`, or `None` for one that is gone.
fn contents(paths: &[PathBuf]) -> Vec<Option<String>> {
    paths.iter().map(|path| fs::read_to_string(path).ok()).collect()
}

/// Returns the name of `path` in `repository` as Git writes it, with slashes.
fn name_in(repository: &TestRepository, path: &Path) -> String {
    let parts = path.strip_prefix(repository.folder()).unwrap_or(path).iter().map(|part| part.to_string_lossy());
    parts.collect::<Vec<_>>().join("/")
}

/// Returns the names of what is staged in `repository`, and the last commit.
///
/// # Errors
///
/// Returns what Git said.
fn staged_and_head(repository: &TestRepository) -> io::Result<(String, String)> {
    Ok((repository.git(["diff", "--cached", "--name-only"])?, repository.git(["rev-parse", "HEAD"])?))
}

/// Returns why a command did not run, or an empty text when it did.
fn refusal(outcome: &CommandOutcome) -> String {
    if let CommandOutcome::Failed { message } = outcome { message.clone() } else { String::new() }
}

/// Covers GITBASE-099: the real changes are committed, and the temporary files beside them stay where they are, whatever the length of their names.
#[test]
fn start_operation_when_committing_all_should_leave_temporary_files_out() {
    for (scope, committed) in
        [(CommitScope::AllChanges, "changed.txt\nnew.txt\nsub/changed.txt"), (CommitScope::ChangesToKnownFiles, "changed.txt\nsub/changed.txt")]
    {
        // Arrange
        let repository = repository_with(&["changed.txt", "sub/changed.txt"]).expect("git works");
        for name in ["changed.txt", "new.txt", "sub/changed.txt"] {
            repository.write(name, "another text\n").expect("the folder is writable");
        }
        let temporaries = leave_temporary_files(&repository).expect("the saves start");
        let before = contents(&temporaries);

        // Act
        let outcome = run(&repository, commit("all of it", scope));

        // Assert
        assert!(matches!(&outcome, Some(OperationOutcome::Succeeded { commit: Some(_) })), "case: {scope:?}: {outcome:?}");
        assert_eq!(repository.git(["show", "--format=", "--name-only", "HEAD"]).ok().as_deref(), Some(committed), "case: {scope:?}");
        assert_eq!(staged_and_head(&repository).map(|(staged, _)| staged).ok().as_deref(), Some(""), "case: {scope:?}");
        assert_eq!(contents(&temporaries), before, "case: {scope:?}");
    }
}

/// Covers GITBASE-099: the temporary files are nothing to commit, and what is said about that does not name them as files that could be added.
#[test]
fn start_operation_when_there_are_only_temporary_files_should_commit_nothing_and_say_so() {
    for scope in [CommitScope::AllChanges, CommitScope::ChangesToKnownFiles] {
        // Arrange
        let repository = repository_with(&["same.txt"]).expect("git works");
        let temporaries = leave_temporary_files(&repository).expect("the saves start");
        let before = (contents(&temporaries), staged_and_head(&repository).expect("git works"));

        // Act
        let outcome = run(&repository, commit("nothing", scope));

        // Assert
        let (_, message) = failure(outcome.clone()).unwrap_or_else(|| panic!("case: {scope:?}: {outcome:?}"));
        assert!(message.as_str().to_lowercase().contains("nothing to commit"), "case: {scope:?}: {}", message.as_str());
        assert!(!message.as_str().contains(".rustide-save"), "case: {scope:?}: {}", message.as_str());
        assert_eq!((contents(&temporaries), staged_and_head(&repository).expect("git works")), before, "case: {scope:?}");
    }
}

/// Covers GITBASE-099: a temporary file is refused by its name, and then nothing else that was named with it is staged either.
#[test]
fn start_operation_when_staging_a_temporary_file_should_refuse_it_by_name_and_stage_nothing() {
    // Arrange
    let repository = repository_with(&["changed.txt"]).expect("git works");
    repository.write("changed.txt", "another text\n").expect("the folder is writable");
    let temporaries = leave_temporary_files(&repository).expect("the saves start");
    let before = (contents(&temporaries), staged_and_head(&repository).expect("git works"));

    for name in temporaries.iter().map(|path| name_in(&repository, path)) {
        for named in [vec![name.as_str()], vec!["changed.txt", name.as_str()], vec![name.as_str(), "changed.txt"]] {
            // Act
            let paths = named.iter().map(|path| RepositoryPath::from_bytes(path.as_bytes().to_vec())).collect();
            let outcome = run(&repository, GitOperation::Stage { paths });

            // Assert
            let (_, message) = failure(outcome.clone()).unwrap_or_else(|| panic!("{named:?}: {outcome:?}"));
            assert!(message.as_str().contains(&name), "{named:?}: {}", message.as_str());
            assert_eq!((contents(&temporaries), staged_and_head(&repository).expect("git works")), before, "{named:?}");
        }
    }
}

/// Covers GITBASE-099: only what a save has left is kept out. A file of the user with a name that resembles it is committed as always.
#[test]
fn start_operation_when_a_name_only_resembles_a_temporary_file_should_commit_it() {
    // Arrange
    let repository = repository_with(&["same.txt"]).expect("git works");
    let names = [
        ".rustide-save-.tmp",
        ".rustide-save-complete-notes.txt.tmp",
        ".rustide-save-notes.txt",
        ".rustide-save-old.tmp/inner.txt",
        "my.rustide-save-0123456789abcdef.tmp",
        "sub/.rustide-save-0123456789abcde.tmp",
    ];
    for name in names {
        repository.write(name, "of the user\n").expect("the folder is writable");
    }
    let _temporaries = leave_temporary_files(&repository).expect("the saves start");

    // Act
    let outcome = run(&repository, commit("mine", CommitScope::AllChanges));

    // Assert
    assert!(matches!(&outcome, Some(OperationOutcome::Succeeded { commit: Some(_) })), "{outcome:?}");
    assert_eq!(repository.git(["show", "--format=", "--name-only", "HEAD"]).ok(), Some(names.join("\n")));
}

/// Covers GITBASE-099: something else has committed a temporary file. From then on it is a file like any other, so its change is listed, staged and committed,
/// and so is that it is gone. A new one beside it stays out all the same.
#[test]
fn start_operation_when_git_tracks_a_temporary_file_should_take_its_changes() {
    for scope in [None, Some(CommitScope::AllChanges), Some(CommitScope::ChangesToKnownFiles)] {
        for is_deleted in [false, true] {
            // Arrange
            let case = format!("{scope:?}, deleted: {is_deleted}");
            let repository = repository_with(&["same.txt"]).expect("git works");
            let tracked =
                start_whole_file(&repository.path("notes.txt"), TEXT.as_bytes(), SaveStep::MarkedComplete).map(|held| held.temporary_path().to_path_buf());
            let path = tracked.expect("the save starts");
            let name = name_in(&repository, &path);
            repository.git(["add", "--force", "--", name.as_str()]).and_then(|_| repository.git(["commit", "--message=by something else"])).expect("git works");
            let changed = if is_deleted { fs::remove_file(&path) } else { fs::write(&path, "another text") };
            changed.expect("the file can be changed");
            let _others = leave_temporary_files(&repository).expect("the saves start");
            let listed = snapshot(&repository).map(|read| files(&read));

            // Act
            let operation = match scope {
                Some(chosen) => commit("its change", chosen),
                None => GitOperation::Stage { paths: vec![RepositoryPath::from_bytes(name.as_bytes().to_vec())] },
            };
            let outcome = run(&repository, operation);

            // Assert
            let kind = if is_deleted { ChangeKind::Deleted } else { ChangeKind::Modified };
            assert_eq!(listed, Ok(vec![file(&name, ChangeSection::Changes, kind)]), "{case}");
            assert!(matches!(&outcome, Some(OperationOutcome::Succeeded { .. })), "{case}: {outcome:?}");
            let taken = if scope.is_some() {
                repository.git(["show", "--format=", "--name-only", "HEAD"])
            } else {
                staged_and_head(&repository).map(|(staged, _)| staged)
            };
            assert_eq!(taken.ok(), Some(name), "{case}");
        }
    }
}

/// Covers GITBASE-099 from the commands to the repository: Stage refuses a temporary file and the folder of one by name, while Stage on a folder and Stage All
/// take everything else.
#[test]
fn stage_when_there_are_temporary_files_should_take_only_the_other_files() {
    // Arrange
    let repository = repository_with(&["changed.txt", "sub/changed.txt"]).expect("git works");
    for name in ["changed.txt", "sub/changed.txt"] {
        repository.write(name, "another text\n").expect("the folder is writable");
    }
    let temporaries = leave_temporary_files(&repository).expect("the saves start");
    let before = contents(&temporaries);
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    let staged = || staged_and_head(&repository).map(|(staged, _)| staged).ok();

    // Act
    let refusals: Vec<(String, String)> = temporaries
        .iter()
        .map(|path| {
            let outcome = shell.run("git.stage", &[("path", &path.to_string_lossy())]);
            shell.finish_reading();
            (path.to_string_lossy().into_owned(), refusal(&outcome))
        })
        .collect();
    let after_refusals = staged();
    shell.run("git.stage", &[("path", &repository.path("sub").to_string_lossy())]);
    shell.finish_reading();
    let after_folder = staged();
    shell.run("git.stage-all", &[]);
    shell.finish_reading();

    // Assert
    for (path, message) in refusals {
        assert!(message.contains(&path), "{path}: {message}");
    }
    assert_eq!(after_refusals.as_deref(), Some(""));
    assert_eq!(after_folder.as_deref(), Some("sub/changed.txt"));
    assert_eq!(staged().as_deref(), Some("changed.txt\nsub/changed.txt"));
    assert_eq!(contents(&temporaries), before);
    shell.pass(PAUSE);
}

/// Covers GITBASE-099 and GITCHANGES-035: when a temporary file is all that is new, Commit All is disabled, says why, and keeps the message.
#[test]
fn commit_all_when_there_are_only_temporary_files_should_refuse_and_commit_nothing() {
    // Arrange
    let repository = repository_with(&["same.txt"]).expect("git works");
    let temporaries = leave_temporary_files(&repository).expect("the saves start");
    let before = (contents(&temporaries), staged_and_head(&repository).expect("git works"));
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    shell.run("git.set-commit-message", &[("text", "nothing")]);

    // Act
    let outcome = shell.run("git.commit-all", &[]);

    // Assert
    shell.finish_reading();
    assert!(!refusal(&outcome).is_empty(), "{outcome:?}");
    assert!(!shell.is_enabled("git.commit-all"));
    assert_eq!(shell.commit_message(), "nothing");
    assert_eq!((contents(&temporaries), staged_and_head(&repository).expect("git works")), before);
    shell.pass(PAUSE);
}
