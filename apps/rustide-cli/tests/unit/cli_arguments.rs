//! Unit tests for [`CliArguments`].

use std::{ffi::OsString, path::PathBuf};

use crate::CliArguments;

/// Returns `texts` as program arguments.
fn arguments(texts: &[&str]) -> Vec<OsString> {
    texts.iter().map(OsString::from).collect()
}

#[test]
fn parse_when_arguments_are_valid_should_read_them() {
    // Arrange
    let cases = [
        (arguments(&["mcp"]), CliArguments::default()),
        (
            arguments(&["mcp", "--solution", "/work/App.slnx", "--allow", "/work", "--allow", "/data"]),
            CliArguments {
                solution: Some(PathBuf::from("/work/App.slnx")),
                allowed_folders: vec![PathBuf::from("/work"), PathBuf::from("/data")],
                is_attaching: false,
                is_keeping_unsaved_work: false,
            },
        ),
        (arguments(&["mcp", "--keep-unsaved-work"]), CliArguments { is_keeping_unsaved_work: true, ..CliArguments::default() }),
        (
            arguments(&["mcp", "--attach", "--allow", "/work"]),
            CliArguments { solution: None, allowed_folders: vec![PathBuf::from("/work")], is_attaching: true, is_keeping_unsaved_work: false },
        ),
    ];

    for (given, expected) in cases {
        // Act
        let parsed = CliArguments::parse(given.clone());

        // Assert
        assert_eq!(parsed, Ok(expected), "case: {given:?}");
    }
}

#[test]
fn parse_when_arguments_are_invalid_should_say_why() {
    // Arrange
    let cases = [
        (arguments(&[]), "mcp"),
        (arguments(&["serve"]), "mcp"),
        (arguments(&["mcp", "--solution"]), "--solution"),
        (arguments(&["mcp", "--allow"]), "--allow"),
        (arguments(&["mcp", "--verbose"]), "--verbose"),
        (arguments(&["mcp", "--attach", "--solution", "/a.sln"]), "--attach"),
        (arguments(&["mcp", "--attach", "--keep-unsaved-work"]), "--keep-unsaved-work"),
    ];

    for (given, named) in cases {
        // Act
        let parsed = CliArguments::parse(given.clone());

        // Assert
        assert!(parsed.as_ref().is_err_and(|message| message.contains(named)), "case: {given:?} gave {parsed:?}");
    }
}
