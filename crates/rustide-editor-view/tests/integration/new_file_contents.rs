//! Integration tests for [`rustide_editor_view::new_file_contents_for`], through which a language says what is in a new file.

use std::path::Path;

use gpui::{App, TestAppContext};
use rustide_editor_view::{LanguageSupport, new_file_contents_for, register_language};
use rustide_language::NewFilePlace;

use crate::editor_fixture::EditorFixture;

/// Returns what a new file `file_name` at the top of a project gets in `context`.
fn contents_of(context: &TestAppContext, file_name: &str) -> String {
    let place = NewFilePlace { file_name: file_name.to_owned(), folders: Vec::new(), root_namespace: None, language_version: None };
    context.read(|app| new_file_contents_for(app, &place))
}

/// Returns a language that serves the files `can_handle` accepts and only says what is in a new one.
fn language_with(can_handle: fn(&Path) -> bool, new_file_contents: Option<fn(&NewFilePlace, &App) -> String>) -> LanguageSupport {
    LanguageSupport {
        can_handle,
        structure_provider: None,
        line_comment: None,
        classifier: None,
        language_service: None,
        indentation_provider: None,
        bracket_pairs: None,
        opening_brace_style: None,
        new_file_contents,
    }
}

/// Covers FILEOP-026: the contents that belong to no language of their own, and nothing for every other file.
#[test]
fn new_file_contents_for_when_only_the_text_editor_is_registered_should_know_json_and_xml() {
    // Arrange
    let cases = [
        ("appsettings.json", "{\n}\n"),
        ("Upper.JSON", "{\n}\n"),
        ("layout.xml", "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"),
        ("App.config", "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"),
        ("notes.txt", ""),
        ("README", ""),
        (".gitignore", ""),
        ("Customer.cs", ""),
        ("json", ""),
    ];

    // Act
    let fixture = EditorFixture::new().expect("the shell can be set up and registers the text editor");

    // Assert
    for (file_name, expected) in cases {
        assert_eq!(contents_of(&fixture.context, file_name), expected, "case: {file_name}");
    }
}

/// Covers FILEOP-027: a language brings its own contents, and one that brings none leaves them to another, as for every other part of a language.
#[test]
fn new_file_contents_for_when_languages_overlap_should_take_the_last_one_that_has_contents() {
    // Arrange
    let context = TestAppContext::single();
    let before = contents_of(&context, "main.sample");
    let is_sample: fn(&Path) -> bool = |path| path.extension().is_some_and(|extension| extension == "sample");

    // Act
    context.update(|app| {
        register_language(app, language_with(|_| true, Some(|_, _| "any".to_owned())));
        register_language(app, language_with(is_sample, Some(|place, _| format!("name {}", place.file_name))));
        register_language(app, language_with(is_sample, None));
    });

    // Assert
    assert_eq!(before, "");
    assert_eq!(contents_of(&context, "main.sample"), "name main.sample");
    assert_eq!(contents_of(&context, "main.other"), "any");
}
