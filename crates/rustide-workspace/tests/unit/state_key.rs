//! Unit tests for [`StateKey`] (ADR 0007, point 5). What damaged keys do is in `hostile_input.rs`.

use std::fs;

use crate::state_key::{KEY_FILE_NAME, StateKey};

#[test]
fn read_or_make_when_there_is_no_key_should_make_one_that_is_read_from_then_on() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let folder = root.path().join("Rustide");
    let before = StateKey::read(&folder).expect("a missing key is no error");

    // Act
    let made = StateKey::read_or_make(&folder).expect("the folder is writable");

    // Assert
    let read = StateKey::read(&folder).expect("the key can be read").expect("there is a key");
    let again = StateKey::read_or_make(&folder).expect("the key can be read");
    assert!(before.is_none());
    assert_eq!([read.mark_of_file(b"text"), again.mark_of_file(b"text")], [made.mark_of_file(b"text"), made.mark_of_file(b"text")]);
}

#[test]
fn read_or_make_when_a_folder_is_in_the_place_of_the_key_should_fail_and_leave_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::create_dir_all(folder.path().join(KEY_FILE_NAME)).expect("the folder can be created");

    // Act
    let made = StateKey::read_or_make(folder.path());

    // Assert
    assert!(made.is_err(), "{made:?}");
    assert!(folder.path().join(KEY_FILE_NAME).is_dir());
}

/// Covers ADR 0007, point 3: a checksum of a value is never the mark of a file.
#[test]
fn checksum_of_value_when_the_content_is_the_same_should_differ_from_the_mark_of_a_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let key = StateKey::read_or_make(folder.path()).expect("the folder is writable");

    // Act
    let checksum = key.checksum_of_value(b"text");

    // Assert
    assert_ne!(checksum, key.mark_of_file(b"text"));
}

#[test]
fn fmt_when_the_key_is_logged_should_not_tell_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let key = StateKey::read_or_make(folder.path()).expect("the folder is writable");

    // Act
    let shown = format!("{key:?}");

    // Assert
    assert_eq!(shown, "StateKey");
}
