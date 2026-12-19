//! Unit tests for the folders that a session gives its agent, and for what it says at its end (EXITING-021).

use std::{
    env,
    io::{self, Write},
    path::PathBuf,
};

use super::{full_paths, report_unsaved};

/// An output that takes nothing.
struct FullOutput;

impl Write for FullOutput {
    fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::StorageFull.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Covers EXITING-021: every document is named, each on a line of its own.
#[test]
fn report_unsaved_when_documents_had_changes_should_name_each_of_them() {
    // Arrange
    let paths = ["/work/Order.cs", "/work/a b/Ümlaut.cs"].map(PathBuf::from);
    let mut output = Vec::new();

    // Act
    let result = report_unsaved(&paths, &mut output);

    // Assert
    assert_eq!(result.map_err(|error| error.kind()), Ok(()));
    let text = String::from_utf8(output).expect("the output is text");
    for path in &paths {
        assert_eq!(text.lines().filter(|line| line.trim() == path.display().to_string()).count(), 1, "{text}");
    }
    assert!(text.lines().count() > paths.len(), "it says what is wrong with them: {text}");
}

#[test]
fn report_unsaved_when_nothing_was_changed_should_say_nothing() {
    // Arrange
    let mut output = Vec::new();

    // Act
    let result = report_unsaved(&[], &mut output);

    // Assert
    assert_eq!(result.map_err(|error| error.kind()), Ok(()));
    assert_eq!(output, Vec::<u8>::new());
}

#[test]
fn report_unsaved_when_nothing_can_be_written_should_return_the_error() {
    // Act
    let result = report_unsaved(&[PathBuf::from("/work/Order.cs")], &mut FullOutput);

    // Assert
    assert_eq!(result.map_err(|error| error.kind()), Err(io::ErrorKind::StorageFull));
}

/// Covers MCPOPTIONS-059 for a folder that is written from the folder the program runs in, which the desktop Rustide does not share.
#[test]
fn full_paths_when_a_folder_is_relative_should_start_from_the_current_folder() {
    // Arrange
    let current = env::current_dir().expect("the tests run in a folder");

    // Act
    let paths = full_paths(&[PathBuf::from("shared"), current.clone()]);

    // Assert
    assert_eq!(paths, Ok(vec![current.join("shared"), current]));
}

#[test]
fn full_paths_when_a_folder_has_no_name_should_fail() {
    // Act
    let paths = full_paths(&[PathBuf::new()]);

    // Assert
    assert!(paths.is_err(), "paths: {paths:?}");
}
