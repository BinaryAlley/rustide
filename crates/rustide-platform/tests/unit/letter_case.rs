//! Unit tests for [`ignores_letter_case`].

use std::fs;

use crate::ignores_letter_case;

#[test]
fn ignores_letter_case_when_called_should_say_what_the_disk_for_temporary_files_does() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(folder.path().join("Order.cs"), "").expect("the file can be written");

    // Act
    let is_ignored = ignores_letter_case();

    // Assert
    assert_eq!(is_ignored, folder.path().join("order.cs").exists());
}
