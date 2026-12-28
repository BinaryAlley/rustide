//! Integration tests for [`read_closed_file`].

use std::fs::{self, File};

use rustide_text::EncodingDetection;
use rustide_user_interface::read_closed_file;

/// The largest size that RENAME-032 allows, in bytes.
const LARGEST: u64 = 64 * 1024 * 1024;

#[test]
fn read_closed_file_when_it_is_small_should_return_its_text() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Cart.cs");
    fs::write(&path, "class Cart { }\n").expect("the file can be written");

    // Act
    let read = read_closed_file(&path, EncodingDetection::default());

    // Assert
    assert_eq!(read.map(|file| file.text), Ok("class Cart { }\n".to_owned()));
}

#[test]
fn read_closed_file_when_it_cannot_be_used_should_say_why() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let large = folder.path().join("Large.cs");
    File::create(&large).and_then(|file| file.set_len(LARGEST + 1)).expect("the file can be made");
    let cases =
        [("missing", folder.path().join("Gone.cs"), "cannot be read"), ("a folder", folder.path().to_path_buf(), "cannot be read"), ("large", large, "64 MB")];

    for (case, path, expected) in cases {
        // Act
        let read = read_closed_file(&path, EncodingDetection::default());

        // Assert
        let reason = read.map(drop).expect_err("the file cannot be used");
        assert!(reason.contains(expected), "case: {case}: {reason}");
    }
}
