//! Integration tests for [`rustide_git::GitProgram`]: the changed files it reads.

use std::{
    fs::{self, File},
    io,
    time::{Duration, SystemTime},
};

use rustide_git::{ChangeKind, ChangeSection, fixtures::TestRepository};
use rustide_platform::fixtures::{SaveStep, start_whole_file};

use crate::reading::{file, files, snapshot};

/// Covers GITCHANGES-049 and GITCHANGES-050: all kinds of changes at once, also in names with spaces and from other alphabets.
#[test]
fn start_read_when_files_changed_in_many_ways_should_list_each_in_its_sections() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    for name in ["both.txt", "deleted here.txt", "deleted.txt", "edited.txt", "moved here.txt", "old name.txt", "same.txt"] {
        repository.write(name, &format!("the text of {name}\n")).expect("the folder is writable");
    }
    repository.commit_file("文件.txt", "text").expect("git works");
    repository.write("both.txt", "staged\n").expect("the folder is writable");
    repository.git(["add", "both.txt"]).expect("git works");
    repository.write("both.txt", "staged and changed\n").expect("the folder is writable");
    repository.git(["rm", "--quiet", "deleted.txt"]).expect("git works");
    repository.git(["mv", "old name.txt", "new name.txt"]).expect("git works");
    fs::remove_file(repository.path("deleted here.txt")).expect("the file is there");
    fs::rename(repository.path("moved here.txt"), repository.path("moved away.txt")).expect("the file is there");
    repository.write("edited.txt", "edited\n").expect("the folder is writable");
    repository.write("文件.txt", "edited\n").expect("the folder is writable");
    repository.write("new folder/one.txt", "new\n").expect("the folder is writable");
    repository.write("new folder/two.txt", "new\n").expect("the folder is writable");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    let changes = |path, kind| file(path, ChangeSection::Changes, kind);
    assert_eq!(
        files(&snapshot),
        [
            file("both.txt", ChangeSection::Staged, ChangeKind::Modified),
            changes("both.txt", ChangeKind::Modified),
            changes("deleted here.txt", ChangeKind::Deleted),
            file("deleted.txt", ChangeSection::Staged, ChangeKind::Deleted),
            changes("edited.txt", ChangeKind::Modified),
            changes("moved away.txt", ChangeKind::Added),
            changes("moved here.txt", ChangeKind::Deleted),
            changes("new folder/one.txt", ChangeKind::Added),
            changes("new folder/two.txt", ChangeKind::Added),
            ("new name.txt".to_owned(), Some("old name.txt".to_owned()), ChangeSection::Staged, ChangeKind::Renamed),
            changes("文件.txt", ChangeKind::Modified),
        ]
    );
}

/// Covers GITBASE-092: Git looks for copies only when the user has set it up to.
#[test]
fn start_read_when_git_looks_for_copies_should_name_the_file_that_was_copied() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let text = "a line that is long enough to be recognized\n".repeat(20);
    repository.commit_file("source.txt", &text).expect("git works");
    repository.git(["config", "status.renames", "copies"]).expect("git works");
    repository.write("copy.txt", &text).expect("the folder is writable");
    repository.write("source.txt", &format!("{text}one more\n")).expect("the folder is writable");
    repository.git(["add", "--all"]).expect("git works");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(
        files(&snapshot),
        [
            ("copy.txt".to_owned(), Some("source.txt".to_owned()), ChangeSection::Staged, ChangeKind::Copied),
            file("source.txt", ChangeSection::Staged, ChangeKind::Modified),
        ]
    );
}

/// Covers GITBASE-090: names that are not valid text. They go into the index directly, because not every disk can hold them, so the files are missing on disk.
#[test]
fn start_read_when_names_are_not_valid_text_should_keep_them_exactly() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.add_to_index(&[("100644", 0, b"caf\xe9.txt"), ("100644", 0, b"two\nlines.txt")]).expect("git works");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(
        files(&snapshot),
        [
            file("\"caf\\351.txt\"", ChangeSection::Staged, ChangeKind::Added),
            file("\"caf\\351.txt\"", ChangeSection::Changes, ChangeKind::Deleted),
            file("two\nlines.txt", ChangeSection::Staged, ChangeKind::Added),
            file("two\nlines.txt", ChangeSection::Changes, ChangeKind::Deleted),
        ]
    );
}

/// Windows limits paths to 260 characters unless a program asks for more.
#[test]
fn start_read_when_a_path_is_very_long_should_list_the_file() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let name = format!("{}deep.txt", ["a", "b", "c", "d", "e"].map(|letter| letter.repeat(60) + "/").concat());
    repository.write(&name, "deep").expect("the folder is writable");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(files(&snapshot), [file(&name, ChangeSection::Changes, ChangeKind::Added)]);
}

/// Covers GITBASE-007: a submodule is one item, whatever changed in it.
#[test]
fn start_read_when_a_submodule_changed_should_list_it_as_one_item() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a").expect("git works");
    repository.git(["clone", "--quiet", ".", "../library"]).expect("git works");
    repository.git(["submodule", "--quiet", "add", "../library", "lib"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "library"]).expect("git works");
    repository.write("lib/a.txt", "changed").expect("the folder is writable");
    repository.write("lib/new.txt", "new").expect("the folder is writable");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(files(&snapshot), [file("lib", ChangeSection::Changes, ChangeKind::Modified)]);
}

/// Covers the edge case of unknown repositories: a filter changes how a file is compared, so without it an unchanged file would show as changed.
#[test]
fn start_read_when_a_filter_converts_files_should_compare_them_as_git_does() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.git(["config", "filter.upper.clean", "tr a-z A-Z"]).expect("git works");
    repository.write(".gitattributes", "*.txt filter=upper\n").expect("the folder is writable");
    repository.commit_file("a.txt", "text\n").expect("git works");
    set_later_time(&repository, "a.txt").expect("the time can be set");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(repository.git(["show", "HEAD:a.txt"]).ok().as_deref(), Some("TEXT"), "the filter ran when the file was committed");
    assert_eq!(files(&snapshot), []);
}

/// Gives the file `name` a later time of change without changing it, so that Git has to compare it.
///
/// # Errors
///
/// Returns what failed.
fn set_later_time(repository: &TestRepository, name: &str) -> io::Result<()> {
    let opened = File::options().write(true).open(repository.path(name))?;
    opened.set_modified(SystemTime::now() + Duration::from_secs(100))
}

/// Covers GITBASE-016: Git would note the file's new time in its index if it were allowed to, and another Git may be working.
#[test]
fn start_read_when_the_index_is_out_of_date_or_locked_should_read_without_writing() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "text\n").expect("git works");
    set_later_time(&repository, "a.txt").expect("the time can be set");
    let before = fs::read(repository.path(".git/index")).expect("the index is there");

    // Act
    let unlocked = snapshot(&repository);
    let after = fs::read(repository.path(".git/index")).expect("the index is there");
    repository.write(".git/index.lock", "").expect("the folder is writable");
    let locked = snapshot(&repository);

    // Assert
    assert!(before == after, "reading changed the index");
    assert_eq!(unlocked.as_ref().map(files), Ok(Vec::new()));
    assert_eq!(locked, unlocked);
    assert!(repository.path(".git/index.lock").exists(), "a lock that another program left is never deleted (GITBASE-095)");
}

/// Covers FILECMD-042: what a save that was cut off has left beside its file is no change of the user, whose file it is or how long its name.
#[test]
fn start_read_when_an_unfinished_save_stays_should_not_list_its_temporary_file() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let long_name = format!("{}.txt", "n".repeat(200));
    for name in ["edited.txt", long_name.as_str()] {
        repository.commit_file(name, "old").expect("git works");
        drop(start_whole_file(&repository.path(name), b"new", SaveStep::MarkedComplete).expect("the save starts"));
    }
    repository.write("edited.txt", "somebody else's").expect("the folder is writable");

    // Act
    let snapshot = snapshot(&repository).expect("the repository can be read");

    // Assert
    assert_eq!(files(&snapshot), [file("edited.txt", ChangeSection::Changes, ChangeKind::Modified)]);
}
