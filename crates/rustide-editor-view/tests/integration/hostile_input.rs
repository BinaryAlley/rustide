//! Hostile-input tests for the text editor: files that are not text, missing files and huge lines.

use std::env;

use rustide_commands::CommandOutcome;
use serde_json::Value;

use crate::editor_fixture::EditorFixture;

#[test]
fn open_file_when_the_file_is_not_text_should_say_so_and_refuse_editing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("image.bin", [0x89, b'P', b'N', b'G', 0xFF, 0xFE, 0x00]).expect("the file can be written");

    // Act
    fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
    let typed = fixture.run("editor.insert-text", &[("text", "x")]);
    let saved = fixture.run("file.save", &[]);

    // Assert
    assert_eq!(fixture.status(), "failed");
    assert!(fixture.state().get("error").and_then(Value::as_str).is_some_and(|error| error.contains("image.bin")));
    assert!(matches!(typed, CommandOutcome::Failed { .. }), "AGENTS.md rule 30: {typed:?}");
    assert_eq!(saved, CommandOutcome::Completed, "the save command runs and reports the failure in the status bar");
}

#[test]
fn open_file_when_the_file_does_not_exist_should_say_it_cannot_be_read() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = env::temp_dir().join("rustide-missing-folder-for-tests").join("missing.cs");

    // Act
    fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);

    // Assert
    assert_eq!(fixture.status(), "failed");
}

#[test]
fn open_file_when_a_line_is_huge_and_braces_are_unbalanced_should_still_edit() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = format!("{}\n}}}}{{{{\n\u{0}\u{1f600}\n", "x".repeat(1_000_000));
    fixture.open("huge.cs", &text).expect("the file opens");

    // Act
    fixture.run("editor.caret-document-end", &[]);
    let typed = fixture.run("editor.insert-text", &[("text", "y")]);
    fixture.run("editor.caret-document-start", &[]);
    fixture.run("editor.caret-line-end", &[]);

    // Assert
    assert_eq!(typed, CommandOutcome::Completed);
    assert_eq!(fixture.selection(), (1_000_000, 1_000_000));
    assert!(fixture.text().ends_with('y'));
}
