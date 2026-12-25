//! Unit tests for the way files on Linux are held so that nobody changes them.

use std::fs;

use tempfile::TempDir;

use crate::{FileBytes, NewFileBytes, file_bytes::linux::is_unchanging_file_system};

#[test]
fn open_when_the_file_has_a_name_should_read_it_and_not_map_it() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("named");
    fs::write(&path, "first").expect("the file can be written");

    // Act
    let opened = FileBytes::open(&path).expect("the file can be opened");

    // Assert
    fs::write(&path, "x").expect("the file can be changed");
    assert!(!opened.is_mapped());
    assert_eq!(opened.bytes(), b"first");
}

/// Covers MEMPROF-100 and MEMPROF-120.
#[test]
fn create_in_when_called_should_show_nothing_in_the_folder() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");

    // Act
    let file = NewFileBytes::create_in(folder.path(), 1).expect("the file can be created");

    // Assert
    assert_eq!(fs::read_dir(folder.path()).expect("the folder can be read").count(), 0);
    drop(file);
}

#[test]
fn is_unchanging_file_system_when_called_should_take_only_known_ones() {
    // Arrange
    let cases = [("ext4", 0xEF53, true), ("Btrfs", 0x9123_683E, true), ("FUSE", 0x6573_5546, false), ("NFS", 0x6969, false), ("none", 0, false)];

    for (case, number, expected) in cases {
        // Act
        let is_unchanging = is_unchanging_file_system(number);

        // Assert
        assert_eq!(is_unchanging, expected, "case: {case}");
    }
}
