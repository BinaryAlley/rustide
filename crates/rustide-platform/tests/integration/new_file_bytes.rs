//! Integration tests for [`NewFileBytes`].

use std::{fs, io};

use rustide_platform::NewFileBytes;
use tempfile::TempDir;

/// Covers MEMPROF-120.
#[test]
fn finish_when_all_bytes_were_written_should_give_them() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let parts = [vec![1_u8; 70_000], Vec::new(), vec![2_u8; 3]];
    let mut file = NewFileBytes::create_in(folder.path(), 70_003).expect("the file can be created");
    for part in &parts {
        file.write(part).expect("the part fits");
    }

    // Act
    let bytes = file.finish().expect("the file is whole");

    // Assert
    assert!(bytes.bytes() == parts.concat());
}

#[test]
fn finish_when_the_file_is_to_be_empty_should_give_no_bytes() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let file = NewFileBytes::create_in(folder.path(), 0).expect("the file can be created");

    // Act
    let bytes = file.finish().expect("an empty file is whole at once");

    // Assert
    assert_eq!(bytes.bytes(), b"");
}

#[test]
fn finish_when_bytes_are_missing_should_return_an_error() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let mut file = NewFileBytes::create_in(folder.path(), 4).expect("the file can be created");
    file.write(b"abc").expect("the bytes fit");

    // Act
    let result = file.finish();

    // Assert
    assert_eq!(result.map(drop).map_err(|error| error.kind()), Err(io::ErrorKind::UnexpectedEof));
}

#[test]
fn write_when_it_goes_past_the_length_should_write_nothing_of_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let mut file = NewFileBytes::create_in(folder.path(), 4).expect("the file can be created");
    file.write(b"abc").expect("the bytes fit");

    // Act
    let result = file.write(b"de");

    // Assert
    assert_eq!(result.map_err(|error| error.kind()), Err(io::ErrorKind::FileTooLarge));
    file.write(b"d").expect("the last byte still fits");
    assert_eq!(file.finish().expect("the file is whole").bytes(), b"abcd");
}

/// Covers MEMPROF-100.
#[test]
fn create_in_when_the_folder_is_missing_should_create_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let wanted = folder.path().join("cache").join("snapshots");

    // Act
    let result = NewFileBytes::create_in(&wanted, 1);

    // Assert
    assert!(wanted.is_dir());
    drop(result.expect("the file can be created"));
}

/// Covers MEMPROF-100.
#[test]
fn drop_when_the_bytes_are_not_needed_any_more_should_leave_nothing_in_the_folder() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let mut unfinished = NewFileBytes::create_in(folder.path(), 8).expect("the file can be created");
    unfinished.write(b"half").expect("the bytes fit");
    let mut finished = NewFileBytes::create_in(folder.path(), 4).expect("a second file can be created");
    finished.write(b"full").expect("the bytes fit");
    let bytes = finished.finish().expect("the file is whole");

    // Act
    drop((unfinished, bytes));

    // Assert
    let left = fs::read_dir(folder.path()).expect("the folder can be read").count();
    assert_eq!(left, 0);
}
