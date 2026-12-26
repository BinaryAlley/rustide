//! Unit tests for [`read_written`]. The writing is tested through the commands.

use std::fs;

use crate::solution_writing::read_written;

/// Covers NEWPROJ-095: a solution file that has the projects and cannot be read is told as changed, so that nobody takes the projects away.
#[test]
fn read_written_when_the_file_cannot_be_read_should_say_that_it_was_changed() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [good, broken] = ["Good.slnx", "Broken.slnx"].map(|name| folder.path().join(name));
    fs::write(&good, "<Solution>\n</Solution>\n").expect("the file can be written");
    fs::write(&broken, "no solution").expect("the file can be written");

    // Act
    let read = [&good, &broken].map(|path| read_written(path).map(|solution| solution.name().to_owned()));

    // Assert
    assert_eq!(read[0].as_deref(), Ok("Good"));
    assert!(read[1].as_ref().is_err_and(|reason| reason.contains("was changed")), "{read:?}");
}
