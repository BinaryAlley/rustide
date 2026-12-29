//! Unit tests for [`read_limited`].

use std::fs;

use crate::{error::LimitedReadError, limited_file::read_limited};

/// Covers DEBUGRUN-184 and REFS-061: a file of exactly the limit is read, and one byte more is too large.
#[test]
fn read_limited_when_the_file_is_near_the_limit_should_read_no_more_than_that() {
    let cases = [(3, Ok(Some(b"abc".to_vec()))), (2, Err(LimitedReadError::TooLarge))];
    for (most_bytes, expected) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("settings.json");
        fs::write(&path, "abc").expect("the file can be written");

        // Act
        let content = read_limited(&path, most_bytes);

        // Assert
        assert_eq!(content, expected, "limit: {most_bytes}");
    }
}

/// Covers DEBUGRUN-180 and DEBUGRUN-184: a missing file is no error, and a folder in its place is one.
#[test]
fn read_limited_when_there_is_no_file_should_tell_nothing_from_something_else() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let missing = read_limited(&folder.path().join("settings.json"), 10);
    let of_folder = read_limited(folder.path(), 10);

    // Assert
    assert_eq!(missing, Ok(None));
    assert_eq!(of_folder, Err(LimitedReadError::Unreadable { reason: "it is not a file".to_owned() }));
}
