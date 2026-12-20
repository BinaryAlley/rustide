//! Unit tests for the recycle bin of Windows. None of them puts anything into it: they only ask.

use std::{fs, io};

use crate::{
    RecycleBinError,
    recycle_bin::windows::{serves, take},
};

/// Covers FILEOP-052: asking changes nothing, for a file as for a folder.
#[test]
fn serves_when_the_item_is_there_should_answer_and_leave_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let (file, folder) = (root.path().join("notes.txt"), root.path().join("inner"));
    fs::write(&file, "text").expect("the file can be written");
    fs::create_dir_all(&folder).expect("the folder can be created");

    for item in [&file, &folder] {
        // Act
        let answer = serves(item);

        // Assert
        assert!(answer.is_ok(), "{}: {answer:?}", item.display());
        assert!(item.exists(), "{}", item.display());
    }
    assert_eq!(fs::read_to_string(file).ok().as_deref(), Some("text"));
}

#[test]
fn serves_when_there_is_nothing_should_return_the_error_of_windows() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let answer = serves(&root.path().join("missing.txt"));

    // Assert
    assert!(answer.as_ref().is_err_and(|error| error.kind() != io::ErrorKind::TimedOut), "{answer:?}");
}

/// Covers FILEOP-053: what the shell cannot find is an error, not a missing bin.
#[test]
fn take_when_there_is_nothing_should_return_the_error_of_windows() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let answer = take(&root.path().join("missing.txt"));

    // Assert
    assert!(matches!(&answer, Err(RecycleBinError::Failed(error)) if error.kind() != io::ErrorKind::TimedOut), "{answer:?}");
}
