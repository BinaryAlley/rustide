//! Integration tests for [`free_space`].

use std::io;

use rustide_platform::free_space;
use tempfile::TempDir;

/// Covers MEMPROF-107.
#[test]
fn free_space_when_the_folder_is_there_should_return_some_bytes() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");

    // Act
    let bytes = free_space(folder.path()).expect("the drive tells");

    // Assert
    assert!(bytes > 0);
}

#[test]
fn free_space_when_the_folder_is_missing_should_return_not_found() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");

    // Act
    let result = free_space(&folder.path().join("missing"));

    // Assert
    assert_eq!(result.map_err(|error| error.kind()), Err(io::ErrorKind::NotFound));
}
