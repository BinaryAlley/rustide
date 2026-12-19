//! Unit tests for [`CommitMessageFiles`].

use std::{fs, path::Path};

use tempfile::TempDir;

use crate::commit_message_files::{CommitMessageFiles, number_for};

/// Covers GITCHANGES-031: what is kept for one repository is not shown for another.
#[test]
fn read_when_messages_were_written_should_return_the_one_of_the_repository() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let files = CommitMessageFiles::new(folder.path().join("not-there-yet"));
    let written = files.write(Path::new("/work/Shop"), "über\n\"quoted\" 文");

    // Act
    let texts = ["/work/Shop", "/work/Shops"].map(|top_folder| files.read(Path::new(top_folder)));

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(texts, ["über\n\"quoted\" 文", ""]);
}

/// The same folder can be written in several ways.
#[test]
fn read_when_the_folder_is_named_in_another_way_should_return_the_same_message() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let repository = folder.path().join("Shop");
    fs::create_dir_all(repository.join("src")).expect("the folder is writable");
    let files = CommitMessageFiles::new(folder.path().join("messages"));
    files.write(&repository, "the message").expect("the folder is writable");

    // Act
    let text = files.read(&repository.join("src").join(".."));

    // Assert
    assert_eq!(text, "the message");
}

#[test]
fn write_when_the_text_is_empty_should_leave_no_file() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let files = CommitMessageFiles::new(folder.path().to_owned());
    files.write(Path::new("/work/Shop"), "a message").expect("the folder is writable");

    // Act
    let results = [files.write(Path::new("/work/Shop"), ""), files.write(Path::new("/work/Shop"), "")];

    // Assert
    assert_eq!(results, [Ok(()), Ok(())], "there is nothing to delete the second time");
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(0));
}

#[test]
fn write_when_the_folder_cannot_be_made_should_say_why() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let taken = folder.path().join("taken");
    fs::write(&taken, "a file").expect("the folder is writable");
    let files = CommitMessageFiles::new(taken);

    // Act
    let result = files.write(Path::new("/work/Shop"), "a message");

    // Assert
    assert!(result.is_err_and(|reason| !reason.is_empty()));
    assert_eq!(files.read(Path::new("/work/Shop")), "");
}

/// Two repositories whose files have the same name must not share a message.
#[test]
fn read_when_the_file_is_of_another_repository_should_return_nothing() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let files = CommitMessageFiles::new(folder.path().to_owned());
    let (path, _) = files.place(Path::new("/work/Shop"));
    fs::write(path, r#"{"repository":"/work/Another","message":"of another one"}"#).expect("the folder is writable");

    // Act
    let text = files.read(Path::new("/work/Shop"));

    // Assert
    assert_eq!(text, "");
}

/// Users have files with these names, so the function must never change. The values are those that its authors published.
#[test]
fn number_for_when_called_should_be_the_published_hash() {
    // Act
    let numbers = [b"".as_slice(), b"a", b"foobar"].map(number_for);

    // Assert
    assert_eq!(numbers, [0xCBF2_9CE4_8422_2325, 0xAF63_DC4C_8601_EC8C, 0x8594_4171_F739_67E8]);
}
