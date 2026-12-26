//! Integration tests for the Git feature's change marks, with the installed Git (GITLINK-030 to GITLINK-034).

use std::{borrow::Cow, fs, path::Path, sync::Arc};

use rustide_commands::CommandError;
use rustide_git::{
    GitProgram, RepositoryPath, RepositoryReader,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_text::{TextEncoding, TextSnapshot, TextVersion};
use rustide_user_interface::{
    ChangeMarkKind, ChangeMarkProvider, ChangeMarks, ChangeMarksReading, DETECT_UTF8, MAXIMUM_CHANGE_MARK_BYTES, SettingsRegistry, SystemEncoding,
};

use crate::git_shell::{GitShell, work_folder, work_path};

/// Returns a snapshot of `text` at version 1.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::new(1))
}

/// Opens `repository` in a shell whose service reads with the installed Git, and waits until its state is read.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_repository(repository: &TestRepository) -> Result<GitShell, CommandError> {
    let program = repository.program();
    let mut shell = GitShell::with_program(&program)?;
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    Ok(shell)
}

/// Returns the reading the registered provider gives for the file at `path` with the text `text`.
///
/// # Errors
///
/// Returns why the provider could not be asked.
fn reading_of(shell: &GitShell, path: &Path, text: &str) -> Result<ChangeMarksReading, String> {
    let provider: Arc<dyn ChangeMarkProvider> =
        shell.context.read(ChangeMarks::provider).ok_or_else(|| "the Git feature registered no change mark provider".to_owned())?;
    Ok(provider.change_marks(path, &snapshot(text)))
}

/// Covers GITLINK-030, GITLINK-031 and GITLINK-032: the marks compare the text with the file's version in the last commit, and each kind stands for its
/// lines.
#[test]
fn change_marks_when_the_file_has_a_commit_should_compare_with_the_last_commit() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Note.txt", "a\nb\nc\n").expect("the file is committed");
    let shell = shell_with_repository(&repository).expect("the shell reads the repository");
    let path = repository.path("Note.txt");

    // Act
    let reading = reading_of(&shell, &path, "a\nB\nc\nd\n").expect("the provider answers");

    // Assert
    let ChangeMarksReading::Marks { version, changes } = reading else { panic!("the file has a committed version: {reading:?}") };
    assert_eq!(version, snapshot("").version());
    let current = snapshot("a\nB\nc\nd\n");
    let kinds: Vec<(ChangeMarkKind, String)> =
        changes.iter().map(|change| (change.kind, current.text_in(change.range.clone()).map_or_default(Cow::into_owned))).collect();
    assert_eq!(kinds, [(ChangeMarkKind::Changed, "B\n".to_owned()), (ChangeMarkKind::Added, "d\n".to_owned())]);
}

/// Covers GITLINK-034 and EDITOR-134: a repository without commits, a folder without a repository, a file outside the repository, a new file, a staged new
/// file and an ignored file have no committed version.
#[test]
fn change_marks_when_the_file_has_no_committed_version_should_say_so() {
    // Arrange: a repository with a commit, and files with no version in it.
    let repository = TestRepository::new().expect("git works");
    repository.commit_file(".gitignore", "Ignored.txt\n").expect("the file is committed");
    repository.commit_file("Known.txt", "a\n").expect("the file is committed");
    repository.write("New.txt", "new\n").expect("the file is written");
    repository.write("Ignored.txt", "ignored\n").expect("the file is written");
    repository.write("Staged.txt", "staged\n").expect("the file is written");
    repository.git(["add", "Staged.txt"]).expect("the file is staged");
    let shell = shell_with_repository(&repository).expect("the shell reads the repository");
    let outside = repository.root().join("Outside.txt");
    fs::write(&outside, "outside\n").expect("the file is written outside the repository");

    // Arrange: an empty repository without a commit.
    let empty = TestRepository::new().expect("git works");
    empty.write("Empty.txt", "text\n").expect("the file is written");
    let empty_shell = shell_with_repository(&empty).expect("the shell reads the repository");

    // Arrange: a folder without a repository.
    let plain = TestRepository::without_repository().expect("the folder is made");
    let plain_shell = shell_with_repository(&plain).expect("the shell reads the repository");

    // Act and assert
    assert_eq!(reading_of(&shell, &repository.path("New.txt"), "new\n").expect("the provider answers"), ChangeMarksReading::NoCommittedVersion);
    assert_eq!(reading_of(&shell, &repository.path("Ignored.txt"), "ignored\n").expect("the provider answers"), ChangeMarksReading::NoCommittedVersion);
    assert_eq!(reading_of(&shell, &repository.path("Staged.txt"), "staged\n").expect("the provider answers"), ChangeMarksReading::NoCommittedVersion);
    assert_eq!(reading_of(&shell, &outside, "outside\n").expect("the provider answers"), ChangeMarksReading::NoCommittedVersion);
    assert_eq!(reading_of(&empty_shell, &empty.path("Empty.txt"), "text\n").expect("the provider answers"), ChangeMarksReading::NoCommittedVersion);
    assert_eq!(reading_of(&plain_shell, &plain.path("Empty.txt"), "text\n").expect("the provider answers"), ChangeMarksReading::NoCommittedVersion);
}

/// Covers GITLINK-032: a file whose text begins with a byte order mark has no marks when the editor's decoded text equals the committed text.
#[test]
fn change_marks_when_the_committed_file_has_a_byte_order_mark_should_compare_the_decoded_text() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    fs::write(repository.path("Bom.cs"), [&[0xEF, 0xBB, 0xBF][..], b"a\nb\n"].concat()).expect("the file is written");
    repository.git(["add", "--all"]).expect("the file is staged");
    repository.git(["commit", "--quiet", "--message", "bom"]).expect("the file is committed");
    let shell = shell_with_repository(&repository).expect("the shell reads the repository");

    // Act
    let reading = reading_of(&shell, &repository.path("Bom.cs"), "a\nb\n").expect("the provider answers");

    // Assert
    assert_eq!(reading, ChangeMarksReading::Marks { version: TextVersion::new(1), changes: Vec::new() });
}

/// Covers ENCODING-020: the committed version is read as the editor reads the file, also after the user turned the detection off or on.
#[test]
fn change_marks_when_the_committed_file_is_in_the_code_page_should_compare_the_text_that_the_editor_shows() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    fs::write(repository.path("Old.txt"), b"caf\xE9\n").expect("the file is written");
    fs::write(repository.path("New.txt"), b"caf\xC3\xA9\n").expect("the file is written");
    repository.git(["add", "--all"]).expect("the files are staged");
    repository.git(["commit", "--quiet", "--message", "encodings"]).expect("the files are committed");
    let shell = shell_with_repository(&repository).expect("the shell reads the repository");
    let choose = |detects_utf8: bool| {
        shell.context.update(|app| {
            SystemEncoding::set(app, TextEncoding::of_code_page(1252));
            SettingsRegistry::set(app, &DETECT_UTF8, detects_utf8);
        });
        shell.context.run_until_parked();
    };
    let unchanged = ChangeMarksReading::Marks { version: TextVersion::new(1), changes: Vec::new() };

    for (detects_utf8, shown) in [(false, "caf\u{c3}\u{a9}\n"), (true, "caf\u{e9}\n")] {
        // Act
        choose(detects_utf8);
        let old = reading_of(&shell, &repository.path("Old.txt"), "caf\u{e9}\n").expect("the provider answers");
        let new = reading_of(&shell, &repository.path("New.txt"), shown).expect("the provider answers");

        // Assert
        assert_eq!((&old, &new), (&unchanged, &unchanged), "detection {detects_utf8}");
    }
}

/// Covers GITLINK-034 and EDITOR-134: a file whose committed version Git cannot give as text within the size marks cover has no committed version.
#[test]
fn change_marks_when_the_committed_file_is_not_text_or_too_large_should_say_it_has_no_committed_version() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    fs::write(repository.path("Binary.bin"), [0xFF, 0xFE, 0x00, 0xD8]).expect("the file is written");
    repository.write("Large.txt", &"x".repeat(MAXIMUM_CHANGE_MARK_BYTES.saturating_add(1))).expect("the file is written");
    repository.git(["add", "--all"]).expect("the files are staged");
    repository.git(["commit", "--quiet", "--message", "files"]).expect("the files are committed");
    let shell = shell_with_repository(&repository).expect("the shell reads the repository");

    // Act
    let binary = reading_of(&shell, &repository.path("Binary.bin"), "").expect("the provider answers");
    let large = reading_of(&shell, &repository.path("Large.txt"), "").expect("the provider answers");

    // Assert
    assert_eq!(binary, ChangeMarksReading::NoCommittedVersion);
    assert_eq!(large, ChangeMarksReading::NoCommittedVersion);
}

/// Covers GITLINK-034: committed text above the size marks cover is not used, even when the reader gives it.
#[test]
fn change_marks_when_the_reader_gives_text_above_the_size_should_say_it_has_no_committed_version() {
    // Arrange
    let mut fixture = RepositorySnapshotFixture::default();
    let snapshot = fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        commit: Override::Fixed(Some("3333333333333333333333333333333333333333".to_owned())),
        branch: Override::Fixed(Some("main".to_owned())),
        files: Override::Fixed(Vec::new()),
        ..RepositorySnapshotOverrides::default()
    });
    let commit = snapshot.commit.clone().unwrap_or_default();
    let shell = GitShell::with_snapshot(&snapshot).expect("the snapshot is read");
    shell.reader.answer_committed_file(&commit, "Big.txt", Some(&"x".repeat(MAXIMUM_CHANGE_MARK_BYTES.saturating_add(1))));

    // Act
    let reading = reading_of(&shell, &work_path("Big.txt"), "").expect("the provider answers");

    // Assert
    assert_eq!(reading, ChangeMarksReading::NoCommittedVersion);
}

/// Covers GITLINK-032 and EDITOR-134: a committed file Git cannot read has no text, whether the program is missing, fails, or the path is not there.
#[test]
fn committed_file_when_git_cannot_read_it_should_give_no_text() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Note.txt", "a\n").expect("the file is committed");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("git works").trim().to_owned();
    let missing = GitProgram::new(repository.root().join("no-such-git"));
    let not_a_program = repository.root().join("not-a-program");
    fs::write(&not_a_program, "not a program").expect("the folder is writable");
    let broken = GitProgram::new(not_a_program);
    let absent = RepositoryPath::from_bytes(b"Absent.txt".to_vec());
    let not_text = RepositoryPath::from_bytes(vec![0xFF]);
    let path = RepositoryPath::from_bytes(b"Note.txt".to_vec());

    // Act
    let found = [
        missing.read_committed_file(&repository.folder(), &commit, &path),
        broken.read_committed_file(&repository.folder(), &commit, &path),
        repository.program().read_committed_file(&repository.folder(), "0000000000000000000000000000000000000000", &path),
        repository.program().read_committed_file(&repository.folder(), &commit, &absent),
        repository.program().read_committed_file(&repository.folder(), &commit, &not_text),
    ];
    let known = repository.program().read_committed_file(&repository.folder(), &commit, &path);

    // Assert
    assert_eq!(found, [None, None, None, None, None]);
    assert_eq!(known, Some("a\n".to_owned()));
}

/// Covers GITBASE-015 and the edge case of a branch switch: after another commit is checked out the marks compare with the new commit's version.
#[test]
fn change_marks_when_a_branch_is_switched_should_compare_with_the_new_commit() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Note.txt", "a\nb\n").expect("the first commit is made");
    let mut shell = shell_with_repository(&repository).expect("the shell reads the repository");
    let path = repository.path("Note.txt");
    let before = reading_of(&shell, &path, "a\nb\n").expect("the provider answers");

    // Act
    repository.git(["checkout", "-b", "other"]).expect("the branch is made");
    repository.commit_file("Note.txt", "a\nx\n").expect("the second commit is made");
    shell.refresh();
    shell.finish_reading();
    let on_other = reading_of(&shell, &path, "a\nb\n").expect("the provider answers");

    // Assert
    assert_eq!(before, ChangeMarksReading::Marks { version: TextVersion::new(1), changes: Vec::new() });
    let ChangeMarksReading::Marks { changes, .. } = on_other else { panic!("the new commit has the file: {on_other:?}") };
    assert_eq!(changes.iter().map(|change| change.kind).collect::<Vec<_>>(), [ChangeMarkKind::Changed]);
}

/// Covers GITLINK-032: the committed text of a file is read once for each file and commit, and read again after a branch switch.
#[test]
fn change_marks_when_asked_again_should_read_committed_text_once_for_each_file_and_commit() {
    // Arrange
    let mut fixture = RepositorySnapshotFixture::default();
    let first = fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        commit: Override::Fixed(Some("1111111111111111111111111111111111111111".to_owned())),
        branch: Override::Fixed(Some("main".to_owned())),
        files: Override::Fixed(Vec::new()),
        ..RepositorySnapshotOverrides::default()
    });
    let second = fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        commit: Override::Fixed(Some("2222222222222222222222222222222222222222".to_owned())),
        branch: Override::Fixed(Some("main".to_owned())),
        files: Override::Fixed(Vec::new()),
        ..RepositorySnapshotOverrides::default()
    });
    let commit = first.commit.clone().unwrap_or_default();
    let mut shell = GitShell::with_snapshot(&first).expect("the snapshot is read");
    shell.reader.answer_committed_file(&commit, "Note.txt", Some("a\nb\n"));
    let provider = shell.context.read(ChangeMarks::provider).expect("the provider is registered");
    let path = work_path("Note.txt");

    // Act
    let _first = provider.change_marks(&path, &snapshot("a\nB\n"));
    let _second = provider.change_marks(&path, &snapshot("a\nb\nC\n"));
    let after_same_commit = shell.reader.committed_file_reads().len();
    shell.refresh();
    shell.answer_next(rustide_git::RepositoryReading::Ready(Box::new(second))).expect("the new commit is read");
    let _third = provider.change_marks(&path, &snapshot("a\nb\n"));

    // Assert
    assert_eq!(after_same_commit, 1);
    assert!(shell.reader.committed_file_reads().len() >= 2, "the new commit reads its own version");
}

/// Covers GITLINK-027, GITLINK-031 and GITLINK-034: files whose committed version is no text, too large, not there or not readable have no marks, and those of
/// the file that is asked for next are right.
#[test]
fn change_marks_when_a_committed_version_has_no_text_should_still_mark_the_next_file() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    fs::write(repository.path("Picture.png"), b"\x89PNG\r\n\x1A\n\0\0").expect("the file is written");
    repository.write("Large.txt", &"x".repeat(MAXIMUM_CHANGE_MARK_BYTES.saturating_add(1))).expect("the file is written");
    repository.write(".gitattributes", "*.fails filter=fails\n").expect("the file is written");
    repository.write("Note.fails", "a\n").expect("the file is written");
    repository.commit_file("Note.txt", "a\n").expect("the files are committed");
    // The user's own configuration, because Rustide waits for a person before it uses a filter that the repository names (GITBASE-103).
    repository.git(["config", "--global", "filter.fails.smudge", "exit 1"]).expect("git works");
    repository.git(["config", "--global", "filter.fails.required", "true"]).expect("git works");
    let shell = shell_with_repository(&repository).expect("the shell reads the repository");

    for name in ["Picture.png", "Large.txt", "Gone.txt", "Note.fails"] {
        // Act
        let without = reading_of(&shell, &repository.path(name), "a\n").expect("the provider answers");
        let next = reading_of(&shell, &repository.path("Note.txt"), "a\nb\n").expect("the provider answers");

        // Assert
        assert_eq!(without, ChangeMarksReading::NoCommittedVersion, "case: {name}");
        assert!(matches!(&next, ChangeMarksReading::Marks { changes, .. } if changes.len() == 1), "case: {name}, {next:?}");
    }
}
