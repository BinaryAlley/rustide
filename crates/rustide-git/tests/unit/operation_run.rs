//! Unit tests for [`OperationRun`].

use std::{
    collections::HashSet,
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use rustide_platform::fixtures::{SaveStep, start_whole_file};
use tempfile::TempDir;

use crate::{
    ChangeKind, ChangeSection, ChangedFile, CommitScope, FailureReason, GitMessage, GitOperation, GitProgram, OperationOutcome, RepositoryPath,
    RepositoryReader as _, RepositoryReading,
    commit_cancellation::CommitCancellation,
    fixtures::TestRepository,
    operation_run::{MAXIMUM_OUTPUT, OperationRun, marker_line, names_lock, read_committed_entries, read_end},
};

/// The outcome of an operation that makes no commit.
const DONE: OperationOutcome = OperationOutcome::Succeeded { commit: None };

/// Returns an operation in `repository` that nobody cancels.
fn run_in(repository: &TestRepository) -> OperationRun {
    OperationRun::new(repository.program(), repository.folder(), Arc::new(CommitCancellation::default()))
}

/// Returns an operation in `repository` with `program` that does not wait for locks, as if Git alone had taken all the time there is for them.
fn impatient_run(repository: &TestRepository, program: GitProgram) -> OperationRun {
    OperationRun { lock_patience: Duration::ZERO, ..OperationRun::new(program, repository.folder(), Arc::new(CommitCancellation::default())) }
}

/// Returns a repository in which the change of `a.txt` is staged and that of `b.txt` is not. Each commit runs a hook that writes a line into the file
/// `hook-runs` around the repository and then does `hook`.
///
/// # Errors
///
/// Returns what Git or the operating system said.
fn repository_with_hook(hook: &str) -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    for name in ["a.txt", "b.txt"] {
        repository.commit_file(name, "first\n")?;
    }
    for name in ["a.txt", "b.txt"] {
        repository.write(name, "second\n")?;
    }
    repository.git(["add", "a.txt"])?;
    write_program(&repository.path(".git/hooks"), "pre-commit", &format!("#!/bin/sh\necho run >> ../hook-runs\n{hook}\n"))?;
    Ok(repository)
}

/// Returns how many times the hook of [`repository_with_hook`] has run.
fn hook_run_count(repository: &TestRepository) -> usize {
    fs::read_to_string(repository.root().join("hook-runs")).map_or(0, |runs| runs.lines().count())
}

/// Writes a program with `text` to the file `name` in `folder` and returns its path.
///
/// # Errors
///
/// Returns why it could not be written.
#[cfg(windows)]
fn write_program(folder: &Path, name: &str, text: &str) -> io::Result<PathBuf> {
    let path = folder.join(name);
    fs::create_dir_all(folder)?;
    fs::write(&path, text).map(|()| path)
}

/// Writes a program with `text` to the file `name` in `folder` and returns its path.
///
/// # Errors
///
/// Returns why it could not be written.
#[cfg(unix)]
fn write_program(folder: &Path, name: &str, text: &str) -> io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;

    let path = folder.join(name);
    fs::create_dir_all(folder)?;
    fs::write(&path, text)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map(|()| path)
}

/// Returns the installed Git as `repository` runs it, with a lock that another program lets go of while Git says that it is in the way.
///
/// # Errors
///
/// Returns why the program that stands for both could not be written.
fn unlocking_program(repository: &TestRepository) -> io::Result<GitProgram> {
    let (name, text) = if cfg!(windows) {
        (
            "unlocking-git.cmd",
            "@echo off\r\ngit %*\r\nset \"result=%errorlevel%\"\r\nif not \"%result%\"==\"0\" if exist .git\\index.lock del .git\\index.lock\r\nexit /b %result%\r\n",
        )
    } else {
        ("unlocking-git", "#!/bin/sh\ngit \"$@\"\nresult=$?\n[ $result -eq 0 ] || rm -f .git/index.lock\nexit $result\n")
    };
    let path = write_program(repository.root(), name, text)?;
    Ok(repository.program_at(path))
}

/// Returns the path with this name.
fn path(name: &str) -> RepositoryPath {
    RepositoryPath::from_bytes(name.as_bytes().to_vec())
}

/// Returns the files of `repository` in their sections, or nothing when it cannot be read.
fn files(repository: &TestRepository) -> Vec<ChangedFile> {
    match repository.program().start_read(&repository.folder()).result.recv_blocking() {
        Ok(RepositoryReading::Ready(snapshot)) => snapshot.files,
        Ok(_) | Err(_) => Vec::new(),
    }
}

/// Returns a file that was not renamed.
fn file(name: &str, section: ChangeSection, kind: ChangeKind) -> ChangedFile {
    ChangedFile { path: path(name), old_path: None, section, kind }
}

/// A folder took the place of a file. Git's patterns would take the name of the file for the folder, and everything in it, though nobody named that.
#[test]
fn finish_when_a_folder_took_the_place_of_a_file_should_act_on_the_file_only() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("place", "a file\n").expect("git works");
    fs::remove_file(repository.path("place")).expect("the file is there");
    repository.write("place/inside.txt", "new\n").expect("the folder is writable");
    let run = run_in(&repository);

    // Act
    let staged = run.finish(&GitOperation::Stage { paths: vec![path("place")] });

    // Assert
    let after_staging = files(&repository);
    assert_eq!(staged, DONE);
    assert_eq!(after_staging, [file("place", ChangeSection::Staged, ChangeKind::Deleted), file("place/inside.txt", ChangeSection::Changes, ChangeKind::Added)]);
    repository.git(["add", "--all"]).expect("git works");
    assert_eq!(run.finish(&GitOperation::Unstage { paths: vec![path("place/inside.txt")] }), DONE);
    assert_eq!(files(&repository), after_staging, "the deletion stays staged");
}

/// Covers GITCHANGES-037, step 2: what another program staged in the last moment could not be told apart when the commit fails.
#[test]
fn finish_when_something_was_staged_meanwhile_should_not_commit_all() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a\n").expect("git works");
    repository.write("a.txt", "staged\n").expect("the folder is writable");
    repository.git(["add", "a.txt"]).expect("git works");
    repository.write("a.txt", "later\n").expect("the folder is writable");
    let before = files(&repository);

    // Act
    let outcome = run_in(&repository).finish(&GitOperation::Commit { message: "all".to_owned(), scope: CommitScope::AllChanges });

    // Assert
    assert!(matches!(&outcome, OperationOutcome::Failed { message, .. } if message.as_str().contains("staged")), "{outcome:?}");
    assert_eq!(files(&repository), before);
    assert_eq!(repository.git(["show", ":a.txt"]).ok().as_deref(), Some("staged"));
}

/// Covers GITBASE-099 and GITCONFLICT-025: a merge whose result equals the last commit is still finished by a commit beside a temporary file.
#[test]
fn finish_when_a_merge_changes_nothing_should_commit_it_and_leave_temporary_files_out() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "first\n").expect("git works");
    repository.git(["checkout", "--quiet", "-b", "topic"]).expect("git works");
    repository.commit_file("a.txt", "topic\n").expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.commit_file("a.txt", "main\n").expect("git works");
    repository.git(["merge", "--quiet", "--no-commit", "--strategy=ours", "topic"]).expect("git works");
    drop(start_whole_file(&repository.path("a.txt"), b"cut off\n", SaveStep::MarkedComplete).expect("the save starts"));

    // Act
    let outcome = run_in(&repository).finish(&GitOperation::Commit { message: "merged".to_owned(), scope: CommitScope::AllChanges });

    // Assert
    assert!(matches!(&outcome, OperationOutcome::Succeeded { commit: Some(_) }), "{outcome:?}");
    assert_eq!(repository.git(["log", "--format=%P", "-1"]).map(|parents| parents.split(' ').count()).ok(), Some(2));
    assert_eq!(repository.git(["ls-files"]).ok().as_deref(), Some("a.txt"));
}

/// Covers GITBASE-032: nothing is committed when the user cancels before Git was started.
#[test]
fn finish_when_the_commit_was_cancelled_before_it_began_should_leave_nothing_staged() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("a.txt", "new\n").expect("the folder is writable");
    let cancellation = Arc::new(CommitCancellation::default());
    Arc::clone(&cancellation).cancel();
    let run = OperationRun::new(repository.program(), repository.folder(), cancellation);

    // Act
    let outcome = run.finish(&GitOperation::Commit { message: "never".to_owned(), scope: CommitScope::AllChanges });

    // Assert
    assert_eq!(outcome, OperationOutcome::Cancelled);
    assert_eq!(files(&repository), [file("a.txt", ChangeSection::Changes, ChangeKind::Added)]);
}

/// Covers GITBASE-037: however long Git takes to say that there is a lock, what can be done by then is done.
#[test]
fn finish_when_the_lock_is_gone_after_the_patience_should_try_once_more() {
    // Arrange
    let repository = repository_with_hook("").expect("git works");
    repository.write(".git/index.lock", "").expect("the folder is writable");
    let run = impatient_run(&repository, unlocking_program(&repository).expect("the folder is writable"));

    // Act
    let outcome = run.finish(&GitOperation::Stage { paths: vec![path("b.txt")] });

    // Assert
    assert_eq!(outcome, DONE);
}

/// Covers GITBASE-037 for a commit, whose hooks run only once, because Git finds the lock before it runs any.
#[test]
fn finish_when_the_lock_is_gone_after_the_patience_should_commit_with_one_run_of_the_hooks() {
    // Arrange
    let repository = repository_with_hook("").expect("git works");
    repository.write(".git/index.lock", "").expect("the folder is writable");
    let run = impatient_run(&repository, unlocking_program(&repository).expect("the folder is writable"));

    // Act
    let outcome = run.finish(&GitOperation::Commit { message: "second".to_owned(), scope: CommitScope::Staged });

    // Assert
    assert!(matches!(outcome, OperationOutcome::Succeeded { commit: Some(_) }), "{outcome:?}");
    assert_eq!(hook_run_count(&repository), 1);
}

/// Covers GITBASE-037 and GITBASE-095: a lock that stays is named and left alone, and no hook runs for a commit that cannot be made.
#[test]
fn finish_when_the_lock_stays_after_the_patience_should_name_it() {
    let cases = [
        ("stage", GitOperation::Stage { paths: vec![path("b.txt")] }),
        ("commit", GitOperation::Commit { message: "second".to_owned(), scope: CommitScope::Staged }),
    ];
    for (case, operation) in cases {
        // Arrange
        let repository = repository_with_hook("").expect("git works");
        repository.write(".git/index.lock", "").expect("the folder is writable");

        // Act
        let outcome = impatient_run(&repository, repository.program()).finish(&operation);

        // Assert
        let OperationOutcome::Failed { reason, message } = outcome else { panic!("case: {case}: {outcome:?}") };
        assert_eq!(reason, FailureReason::Locked, "case: {case}");
        assert!(message.as_str().contains("index.lock"), "case: {case}: {}", message.as_str());
        assert!(repository.path(".git/index.lock").exists(), "case: {case}");
        assert_eq!(hook_run_count(&repository), 0, "case: {case}");
    }
}

/// A hook that meets a lock has done a part of its work, which must not be done twice.
#[test]
fn finish_when_a_hook_says_that_there_is_a_lock_should_not_run_it_again() {
    // Arrange
    let repository = repository_with_hook("echo \"fatal: Unable to create '$PWD/.git/index.lock': File exists.\" >&2\nexit 1").expect("git works");

    // Act
    let outcome = run_in(&repository).finish(&GitOperation::Commit { message: "second".to_owned(), scope: CommitScope::Staged });

    // Assert
    assert!(matches!(outcome, OperationOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(hook_run_count(&repository), 1);
}

/// Covers GITCONFLICT-021.
#[test]
fn marker_line_when_a_file_is_searched_should_find_only_the_marks_of_git() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let place = folder.path().join("a.txt");
    let long_line = "x".repeat(100_000);
    let cases = [
        ("nothing", String::new(), None),
        ("a heading", "Title\n=======\n".to_owned(), None),
        ("a line of arrows", "<<<<<<<<text\n<<<<<< HEAD\n".to_owned(), None),
        ("the first mark", "one\r\n<<<<<<< HEAD\r\n".to_owned(), Some(2)),
        ("a longer mark", "<<<<<<<<<<<<<<< HEAD\n".to_owned(), Some(1)),
        ("only the last mark is left", format!("{long_line}\n{long_line}<<<<<<< no\n>>>>>>>"), Some(3)),
    ];

    for (case, text, expected) in cases {
        fs::write(&place, text).expect("the folder is writable");

        // Act
        let line = marker_line(&place);

        // Assert
        assert_eq!(line.ok(), Some(expected), "case: {case}");
    }
    assert_eq!(marker_line(folder.path()).ok(), Some(None), "a folder holds no lines");
    assert_eq!(marker_line(&folder.path().join("gone.txt")).ok(), Some(None));
}

/// Covers GITBASE-095: only a lock that is there can be in the way, whatever else Git or a hook writes.
#[test]
fn names_lock_when_git_names_a_file_should_look_for_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let place = folder.path().join("it's here");
    fs::create_dir_all(&place).expect("the folder is writable");
    fs::write(place.join("index.lock"), "").expect("the folder is writable");
    let there = format!("fatal: Unable to create '{}': File exists.", place.join("index.lock").display());
    let gone = format!("fatal: Unable to create '{}': File exists.", place.join("HEAD.lock").display());
    let cases = [
        (there, true),
        (gone, false),
        ("error: could not lock config file /home/ada/.gitconfig: File exists".to_owned(), true),
        ("error: could not lock config file /home/ada/.gitconfig: Permission denied".to_owned(), false),
        ("Cargo.lock' is out of date".to_owned(), false),
    ];

    for (text, expected) in cases {
        // Act
        let is_lock = names_lock(&text);

        // Assert
        assert_eq!(is_lock, expected, "case: {text}");
    }
}

#[test]
fn read_committed_entries_when_git_prints_something_else_should_fail() {
    // Arrange
    let cases: [&[u8]; 4] = [b"no colon\0a.txt\0", b":100644 000000 1111 D\0a.txt\0", b":100644 000000 1111 0000 D\0", b":100644 000000 1111 0000 D"];

    for output in cases {
        // Act
        let entries = read_committed_entries(&mut &*output, &HashSet::new());

        // Assert
        assert!(entries.is_err(), "case: {:?}", String::from_utf8_lossy(output));
    }
}

/// Covers GITBASE-036: an address whose beginning was cut off would not be recognized.
#[test]
fn read_end_when_a_hook_wrote_very_much_should_not_begin_inside_an_address() {
    // Arrange
    let address = "https://ada:s3cret@example.invalid/shop";
    let mut output = tempfile::tempfile().expect("a temporary file can be created");
    let rest = usize::try_from(MAXIMUM_OUTPUT).expect("the limit is small") - "s3cret@example.invalid/shop".len();
    output.write_all(format!("{address}{}", " end".repeat(rest / 4 + 1).get(..rest).expect("it is long enough")).as_bytes()).expect("the file is writable");

    // Act
    let bytes = read_end(output).expect("the file can be read");

    // Assert
    let message = GitMessage::from_output(&bytes);
    assert!(!String::from_utf8_lossy(&bytes).contains("s3cret"));
    assert!(message.is_shortened() && message.as_str().contains("end"));
}
