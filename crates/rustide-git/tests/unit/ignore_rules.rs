//! Unit tests for the `.gitignore` patterns and lines of the ignore commands.

use crate::{
    RepositoryPath,
    ignore_rules::{extension_pattern, path_pattern, with_entries},
};

#[test]
fn path_pattern_when_called_should_anchor_the_path_and_escape_special_characters() {
    // Arrange
    let path = RepositoryPath::from_bytes(b"logs/app [1]*.log".to_vec());

    // Act
    let pattern = path_pattern(&path);

    // Assert
    assert_eq!(pattern, Ok("/logs/app \\[1\\]\\*.log".to_owned()));
}

#[test]
fn path_pattern_when_the_name_has_a_line_break_should_refuse() {
    // Arrange
    let path = RepositoryPath::from_bytes(b"one\ntwo.txt".to_vec());

    // Act
    let pattern = path_pattern(&path);

    // Assert
    assert!(pattern.as_ref().is_err_and(|message| message.contains("line break")), "{pattern:?}");
}

#[test]
fn extension_pattern_when_the_file_has_an_extension_should_make_a_pattern_for_it() {
    // Arrange
    let files = [("src/app.log", "*.log"), ("image.PNG", "*.PNG"), ("Makefile", "/Makefile"), (".hidden", "/.hidden")];

    for (name, expected) in files {
        // Act
        let pattern = extension_pattern(&RepositoryPath::from_bytes(name.as_bytes().to_vec()));

        // Assert
        assert_eq!(pattern, Ok(expected.to_owned()), "case: {name}");
    }
}

#[test]
fn with_entries_when_lines_are_there_or_new_should_keep_the_existing_ones_and_separate_new_lines() {
    // Arrange
    let existing = b"bin/\n*.log";
    let entries = ["*.log".to_owned(), "/secret.txt".to_owned()];

    // Act
    let content = with_entries(existing, &entries);

    // Assert
    assert_eq!(String::from_utf8(content).ok().as_deref(), Some("bin/\n*.log\n/secret.txt\n"));
    assert_eq!(with_entries(b"", &["/a.txt".to_owned()]), b"/a.txt\n");
}
