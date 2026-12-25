//! Integration tests for [`FileBytes`].

use std::{fs, io, thread};

use rustide_platform::FileBytes;
use tempfile::TempDir;

/// Covers MEMPROF-120.
#[test]
fn open_when_a_file_is_there_should_give_its_bytes() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let content: Vec<u8> = (0..=250_u8).cycle().take(100_003).collect();
    let cases = [("empty", 0), ("one byte", 1), ("not a whole number", 9), ("several pages", content.len())];

    for (case, length) in cases {
        let path = folder.path().join(case);
        let expected = content.get(..length).expect("the content is long enough");
        fs::write(&path, expected).expect("the file can be written");

        // Act
        let opened = FileBytes::open(&path).expect("the file can be opened");

        // Assert
        assert!(opened.bytes() == expected, "case: {case}");
    }
}

/// Covers MEMPROF-120.
#[test]
fn bytes_when_called_should_begin_where_numbers_of_32_and_64_bits_can() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("numbers");
    let numbers = [1_u64, u64::MAX, 3];
    fs::write(&path, bytemuck::cast_slice::<u64, u8>(&numbers)).expect("the file can be written");
    let opened = FileBytes::open(&path).expect("the file can be opened");

    // Act
    let bytes = opened.bytes();

    // Assert
    assert_eq!(bytemuck::try_cast_slice::<u8, u64>(bytes), Ok(numbers.as_slice()));
    assert_eq!(bytemuck::try_cast_slice::<u8, u32>(bytes), Ok(bytemuck::cast_slice::<u64, u32>(&numbers)));
}

#[test]
fn bytes_when_another_thread_reads_should_give_it_the_same() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("shared");
    fs::write(&path, "shared bytes").expect("the file can be written");
    let opened = FileBytes::open(&path).expect("the file can be opened");

    // Act
    let read = thread::scope(|scope| scope.spawn(|| opened.bytes().to_vec()).join());

    // Assert
    assert_eq!(read.ok(), Some(b"shared bytes".to_vec()));
}

#[test]
fn open_when_there_is_no_file_should_return_why() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let cases = [("missing", folder.path().join("missing"), io::ErrorKind::NotFound), ("a folder", folder.path().to_path_buf(), io::ErrorKind::InvalidInput)];

    for (case, path, expected) in cases {
        // Act
        let result = FileBytes::open(&path);

        // Assert
        assert_eq!(result.map(drop).map_err(|error| error.kind()), Err(expected), "case: {case}");
    }
}

#[test]
fn fmt_when_called_should_not_print_the_bytes() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("large");
    fs::write(&path, vec![7_u8; 10_000]).expect("the file can be written");
    let opened = FileBytes::open(&path).expect("the file can be opened");

    // Act
    let shown = format!("{opened:?}");

    // Assert
    assert!(shown.contains("10000"), "unexpected text: {shown}");
    assert!(shown.len() < 200, "unexpected length: {}", shown.len());
}
