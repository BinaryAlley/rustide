//! Integration tests for the L3 sweep of the Git feature's change marks (GITLINK-002, GITLINK-030 to GITLINK-034, EDITOR-134).

use std::{path::Path, sync::Arc};

use rustide_commands::CommandError;
use rustide_git::{
    RepositoryReading,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::{ChangeMarkKind, ChangeMarkProvider, ChangeMarks, ChangeMarksReading};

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

/// Covers GITLINK-030 and EDITOR-134: on a file system that ignores the case of names, a file opened under another spelling than Git's tree still
/// compares with its version in the last commit.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn change_marks_when_the_file_is_opened_with_another_case_should_compare_with_its_commit() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Note.txt", "a\nb\nc\n").expect("the file is committed");
    let shell = shell_with_repository(&repository).expect("the shell reads the repository");
    let path = repository.path("NOTE.TXT");

    // Act
    let reading = reading_of(&shell, &path, "a\nB\nc\n").expect("the provider answers");

    // Assert
    let ChangeMarksReading::Marks { changes, .. } = reading else { panic!("the file has a committed version: {reading:?}") };
    assert_eq!(changes.iter().map(|change| change.kind).collect::<Vec<_>>(), [ChangeMarkKind::Changed]);
}

/// Covers GITLINK-002 and the edge case of a branch switch: when the checked-out commit changes, the Git feature tells every editor that its marks must
/// be worked out again for the new commit.
#[test]
fn change_marks_when_a_branch_is_switched_should_tell_editors_to_ask_again() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Note.txt", "a\nb\n").expect("the first commit is made");
    let mut shell = shell_with_repository(&repository).expect("the shell reads the repository");
    let before = shell.context.read(ChangeMarks::change_count);

    // Act
    repository.git(["checkout", "-b", "other"]).expect("the branch is made");
    repository.commit_file("Note.txt", "a\nx\n").expect("the second commit is made");
    shell.refresh();
    shell.finish_reading();
    let after = shell.context.read(ChangeMarks::change_count);

    // Assert
    assert!(after > before, "the editors were told that the commit their marks compare with changed");
}

/// Covers GITLINK-032: the committed text is read once for each file and commit, also when a commit that was read before is checked out again.
#[test]
fn change_marks_when_a_commit_is_visited_again_should_not_read_its_file_again() {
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
    let first_commit = first.commit.clone().unwrap_or_default();
    let second_commit = second.commit.clone().unwrap_or_default();
    let mut shell = GitShell::with_snapshot(&first).expect("the snapshot is read");
    shell.reader.answer_committed_file(&first_commit, "Note.txt", Some("a\nb\n"));
    shell.reader.answer_committed_file(&second_commit, "Note.txt", Some("a\nx\n"));
    let provider = shell.context.read(ChangeMarks::provider).expect("the provider is registered");
    let path = work_path("Note.txt");
    let on_first = provider.change_marks(&path, &snapshot("a\nB\n"));
    shell.refresh();
    shell.answer_next(RepositoryReading::Ready(Box::new(second))).expect("the second commit is read");
    let on_second = provider.change_marks(&path, &snapshot("a\nB\n"));
    let reads_before_returning = shell.reader.committed_file_reads().len();
    shell.refresh();
    shell.answer_next(RepositoryReading::Ready(Box::new(first))).expect("the first commit is read again");

    // Act
    let back_on_first = provider.change_marks(&path, &snapshot("a\nB\n"));

    // Assert
    assert_eq!(reads_before_returning, 2, "each commit read its file once");
    assert_eq!(shell.reader.committed_file_reads().len(), reads_before_returning, "the first commit's file comes from what was read before");
    assert_eq!(back_on_first, on_first);
    assert!(matches!(on_second, ChangeMarksReading::Marks { .. }), "the second commit answered with marks: {on_second:?}");
}

/// Covers GITLINK-032 and GITLINK-030: a committed file in a folder whose name has spaces and non-Latin letters is read by its path exactly.
#[test]
fn change_marks_when_the_file_name_has_spaces_and_non_latin_letters_should_compare_with_its_commit() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("My Folder/Ünicode Note.txt", "a\nb\n").expect("the file is committed");
    let shell = shell_with_repository(&repository).expect("the shell reads the repository");
    let path = repository.path("My Folder/Ünicode Note.txt");

    // Act
    let reading = reading_of(&shell, &path, "a\nB\n").expect("the provider answers");

    // Assert
    let ChangeMarksReading::Marks { changes, .. } = reading else { panic!("the file has a committed version: {reading:?}") };
    assert_eq!(changes.iter().map(|change| change.kind).collect::<Vec<_>>(), [ChangeMarkKind::Changed]);
}
