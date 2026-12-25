//! Unit tests for [`FileBytes`].

use std::{
    fs::{self, File},
    io,
};

use tempfile::TempDir;

use crate::{FileBytes, NewFileBytes, file_bytes::OpenedFile};

#[test]
fn from_opened_when_the_file_could_change_should_read_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("changing");
    let cases = [("empty", Vec::new()), ("one byte", vec![9]), ("whole numbers", vec![1; 16]), ("a rest", (0..=200).collect::<Vec<u8>>())];

    for (case, content) in cases {
        fs::write(&path, &content).expect("the file can be written");
        let file = File::open(&path).expect("the file can be opened");

        // Act
        let bytes = FileBytes::from_opened(OpenedFile { file, is_unchanging: false }).expect("the file can be read");

        // Assert
        fs::write(&path, "other").expect("the file can be changed");
        assert!(!bytes.is_mapped(), "case: {case}");
        assert_eq!(bytes.bytes(), content, "case: {case}");
    }
}

/// Covers MEMPROF-120.
#[test]
fn bytes_when_the_file_was_mapped_or_read_should_begin_where_numbers_of_64_bits_can() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let numbers: Vec<u64> = (0..10_000).collect();
    let mut file = NewFileBytes::create_in(folder.path(), 80_000).expect("the file can be created");
    file.write(bytemuck::cast_slice(&numbers)).expect("the numbers fit");
    let path = folder.path().join("read");
    fs::write(&path, bytemuck::cast_slice::<u64, u8>(&numbers)).expect("the file can be written");
    let read = FileBytes::read(File::open(&path).expect("the file can be opened"), 80_000);
    let cases = [("written", file.finish()), ("read", read)];

    for (case, content) in cases {
        let content = content.expect("the file can be read");

        // Act
        let bytes = content.bytes();

        // Assert
        assert!(bytemuck::try_cast_slice::<u8, u64>(bytes) == Ok(numbers.as_slice()), "case: {case}");
    }
}

#[test]
fn read_when_the_file_is_shorter_than_it_was_should_return_unexpected_end() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("shortened");
    fs::write(&path, "short").expect("the file can be written");
    let file = File::open(&path).expect("the file can be opened");

    // Act
    let result = FileBytes::read(file, 100);

    // Assert
    assert_eq!(result.map(drop).map_err(|error| error.kind()), Err(io::ErrorKind::UnexpectedEof));
}

#[test]
fn read_when_the_length_is_more_than_there_is_memory_should_return_out_of_memory() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("huge");
    fs::write(&path, "small").expect("the file can be written");
    let file = File::open(&path).expect("the file can be opened");

    // Act
    let result = FileBytes::read(file, usize::MAX);

    // Assert
    assert_eq!(result.map(drop).map_err(|error| error.kind()), Err(io::ErrorKind::OutOfMemory));
}
