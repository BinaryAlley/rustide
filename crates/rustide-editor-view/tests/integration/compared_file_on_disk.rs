//! Integration tests for what a comparison and open documents do when a file changes on the disk (specs/editor/comparison.md, COMPARE-051;
//! specs/shell/changes-outside.md, OUTSIDE-004, OUTSIDE-011 and OUTSIDE-030).

use std::{
    fs,
    path::{Path, PathBuf},
    slice,
};

use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{StateRegistry, StatusMessage, follow_changed_files};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Compares the file at `file` with an earlier version of it that has the text `earlier`, and lets everything be found out.
///
/// # Errors
///
/// Returns why the comparison did not open.
fn compare(fixture: &EditorFixture, file: &Path, earlier: &str) -> Result<(), String> {
    let comparison = ComparisonWithFile {
        file: file.to_path_buf(),
        earlier_path: file.to_path_buf(),
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    fixture.context.update(|app| comparison.open(app))?;
    fixture.wait_for_structure();
    Ok(())
}

/// Tells the documents of `fixture` that the file at `file` changed, and lets everything happen that follows.
fn follow(fixture: &EditorFixture, file: &PathBuf) {
    fixture.context.update(|app| follow_changed_files(&fixture.documents, slice::from_ref(file), app));
    fixture.wait_for_structure();
}

/// Returns the text at the right of each open comparison, in tab order.
fn right_texts(fixture: &EditorFixture) -> Vec<String> {
    fixture.context.read(|app| {
        let entries = fixture.documents.read(app).documents();
        let comparisons = entries.into_iter().filter_map(|entry| entry.view().clone().downcast::<ComparisonDocument>().ok());
        comparisons.filter_map(|view| Some(view.read(app).editor(ComparedSide::Right).read(app).model()?.snapshot().to_text())).collect()
    })
}

/// Returns the state `name` as the user reads it.
fn state(fixture: &EditorFixture, name: &'static str) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, name)).unwrap_or_default()
}

/// Returns the paths of the tabs that show files.
fn file_tabs(fixture: &EditorFixture) -> Vec<PathBuf> {
    fixture.context.read(|app| {
        let well = fixture.documents.read(app);
        let entries = well.documents().into_iter().filter(|entry| entry.is_file_document() && well.has_tab(entry.path()));
        entries.map(|entry| entry.path().to_path_buf()).collect()
    })
}

/// Covers COMPARE-051 and OUTSIDE-011: a file that is only compared, without a tab of its own, takes the text of the disk and is compared again. It gets no
/// tab by that, and Undo has the earlier text.
#[test]
fn follow_changed_files_when_the_file_is_only_compared_should_show_the_new_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", "one\ntwo\n").expect("the file can be written");
    compare(&fixture, &file, "one\nolder\n").expect("the comparison opens");
    let before = right_texts(&fixture);
    fs::write(&file, "one\nother\nthree\n").expect("the file can be written");

    // Act
    follow(&fixture, &file);

    // Assert
    assert_eq!(before, ["one\ntwo\n"]);
    assert_eq!(right_texts(&fixture), ["one\nother\nthree\n"]);
    assert_eq!(state(&fixture, "comparison.active")["differenceCount"], json!(1));
    assert_eq!(file_tabs(&fixture), Vec::<PathBuf>::new());
    fixture.run("edit.undo", &[]);
    assert_eq!(right_texts(&fixture), ["one\ntwo\n"]);
}

/// Covers COMPARE-049, COMPARE-107 and OUTSIDE-030: when a file that is only compared is gone, its text stays and counts as changed, without a tab of its own,
/// and it is said that the file is missing.
#[test]
fn follow_changed_files_when_the_compared_file_is_gone_should_keep_its_text_without_a_tab() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", "one\n").expect("the file can be written");
    compare(&fixture, &file, "older\n").expect("the comparison opens");
    fs::remove_file(&file).expect("the file is there");

    // Act
    follow(&fixture, &file);

    // Assert
    let documents = state(&fixture, "shell.documents");
    assert_eq!(right_texts(&fixture), ["one\n"]);
    assert_eq!(file_tabs(&fixture), Vec::<PathBuf>::new());
    assert_eq!(documents["withoutTab"][0]["path"], json!(file.to_string_lossy()));
    assert!(documents.to_string().contains(r#""diskState":"missing""#), "{documents}");
}

/// Covers OUTSIDE-004: a document with unsaved edits is not said to differ from the disk, and nobody is asked, when its file has the content that it had, as
/// after an operation of Git that has written other files only.
#[test]
fn follow_changed_files_when_the_file_has_the_same_content_should_leave_unsaved_edits_alone() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.open("Shelf.cs", "one\n").expect("the file opens");
    fixture.type_text("x");
    let edited = fixture.text();
    let is_said_to_differ = |known: &EditorFixture| state(known, "shell.documents").to_string().contains(r#""diskState":"differs""#);

    // Act
    follow(&fixture, &file);
    let after_nothing = is_said_to_differ(&fixture);
    fs::write(&file, "other\n").expect("the file can be written");
    follow(&fixture, &file);

    // Assert
    assert!(!after_nothing, "{}", state(&fixture, "shell.documents"));
    assert!(is_said_to_differ(&fixture), "a real change is still noticed: {}", state(&fixture, "shell.documents"));
    assert_eq!(fixture.text(), edited);
    assert_eq!(fixture.context.read(|app| StatusMessage::text(app).to_string()), "Ready");
}
