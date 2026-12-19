//! Hostile-input tests for the text editor: files that are not text, missing files and huge lines, and answers of a
//! language service that no well-behaved one gives for the completion list.

use std::{env, sync::Arc};

use rustide_commands::CommandOutcome;
use rustide_language::{
    CompletionInsertion, CompletionList,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, TextEdit, TextVersion};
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

/// A C# file of our own with a two-byte character in a comment and an empty line in a method body, where the tests type.
const GARDEN: &str = "class Garden\n{\n    // \u{e9}\n    void Grow()\n    {\n        \n    }\n}\n";

/// Returns the offset in [`GARDEN`] of the end of the empty line's indentation, where the tests type.
fn body() -> usize {
    GARDEN.find("        \n").map_or(0, |start| start + 8)
}

/// Returns [`GARDEN`] with `typed` on its empty line, after the indentation.
fn garden_with(typed: &str) -> String {
    format!("class Garden\n{{\n    // \u{e9}\n    void Grow()\n    {{\n        {typed}\n    }}\n}}\n")
}

/// Returns the offset inside the two-byte character of [`GARDEN`].
fn inside_a_character() -> usize {
    GARDEN.find('\u{e9}').map_or(0, |start| start + 1)
}

/// Registers `service` for C# files, opens [`GARDEN`] as `Garden.cs` and puts the caret on its empty line.
///
/// # Errors
///
/// Returns why the file could not be opened.
fn open_garden(fixture: &EditorFixture, service: &Arc<FakeLanguageService>) -> Result<(), String> {
    fixture.classify_csharp_semantically_with(service);
    fixture.open("Garden.cs", GARDEN)?;
    fixture.run("editor.set-selection", &[("anchor", &body().to_string())]);
    Ok(())
}

#[test]
fn answer_completion_when_the_document_was_closed_should_drop_the_answer() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(item_fixture.create_many(5));
    service.hold_completions();
    open_garden(&fixture, &service).expect("the file opens");
    fixture.type_text("p");
    let asked = fixture.run("window.close-document", &[]);
    // EDITOR-081: the typed character left unsaved changes, so closing asks first; not saving closes the document.
    fixture.answer_question(&asked, "dont-save").expect("closing asks first");

    // Act
    service.answer_completion(0);
    fixture.settle();

    // Assert
    assert!(service.is_completion_cancelled(0), "closing the document dropped its request");
    assert_eq!(fixture.state(), Value::Null, "no document is open");
}

#[test]
fn answer_completion_with_when_the_span_is_not_a_range_of_the_text_should_open_no_list() {
    // Arrange
    let cases = [
        ("past the end of the text", ByteOffset::new(GARDEN.len() + 10)..ByteOffset::new(GARDEN.len() + 20)),
        ("inverted", ByteOffset::new(body() + 1)..ByteOffset::new(body())),
        ("starting inside a character", ByteOffset::new(inside_a_character())..ByteOffset::new(body() + 1)),
        ("at the largest offsets", ByteOffset::new(usize::MAX)..ByteOffset::new(usize::MAX)),
    ];

    for (case, span) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let mut item_fixture = CompletionItemFixture::default();
        let service = Arc::new(FakeLanguageService::default());
        service.hold_completions();
        open_garden(&fixture, &service).expect("the file opens");
        fixture.type_text("p");
        let version = service.complete_calls().first().map(|(_, snapshot, _, _)| snapshot.version()).expect("the editor asked for a list");
        let list = CompletionList { version, span, items: item_fixture.create_many(3), is_suggestion_mode_required: false };

        // Act
        service.answer_completion_with(0, Ok(Some(list)));
        fixture.settle();

        // Assert
        assert_eq!(fixture.state().get("completionList"), Some(&Value::Null), "case: {case}");
        assert_eq!(fixture.text(), garden_with("p"), "case: {case}");
        assert_eq!(fixture.run("editor.insert-text", &[("text", "l")]), CommandOutcome::Completed, "case: {case}: typing goes on");
    }
}

#[test]
fn answer_completion_with_when_the_version_was_never_given_should_open_no_list() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.hold_completions();
    open_garden(&fixture, &service).expect("the file opens");
    fixture.type_text("p");
    let list = CompletionList {
        version: TextVersion::new(u64::MAX),
        span: ByteOffset::new(body())..ByteOffset::new(body() + 1),
        items: item_fixture.create_many(3),
        is_suggestion_mode_required: false,
    };

    // Act
    service.answer_completion_with(0, Ok(Some(list)));
    fixture.settle();

    // Assert
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(fixture.text(), garden_with("p"));
}

#[test]
fn insert_text_when_the_list_is_huge_should_open_it_with_every_item() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(item_fixture.create_many(20_000));
    open_garden(&fixture, &service).expect("the file opens");

    // Act
    fixture.type_text(".");

    // Assert
    let list = fixture.state().get("completionList").cloned().unwrap_or(Value::Null);
    assert_eq!(list.get("items").and_then(Value::as_array).map(Vec::len), Some(20_000));
    assert_eq!(list.pointer("/selection/index").and_then(Value::as_u64), Some(0));
}

#[test]
fn list_commands_when_the_item_or_row_does_not_exist_should_fail_and_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(item_fixture.create_many(5));
    open_garden(&fixture, &service).expect("the file opens");
    fixture.type_text(".");
    let before = fixture.state().get("completionList").cloned();
    let cases: [(&'static str, &str, &str); 8] = [
        ("completion.select-item", "index", "5"),
        ("completion.select-item", "index", "999999"),
        ("completion.select-item", "index", "-1"),
        ("completion.select-item", "index", "first"),
        ("completion.commit-item", "index", "5"),
        ("completion.commit-item", "index", ""),
        ("completion.scroll", "rows", "many"),
        ("completion.scroll", "rows", "1.5"),
    ];

    for (id, name, value) in cases {
        // Act
        let outcome = fixture.run(id, &[(name, value)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{id} {value:?}: {outcome:?}");
        assert_eq!(fixture.text(), garden_with("."), "{id} {value:?}");
        assert_eq!(fixture.state().get("completionList").cloned(), before, "{id} {value:?}");
    }
}

#[test]
fn commit_when_the_language_service_gives_edits_that_do_not_fit_the_text_should_leave_it_unchanged() {
    // Arrange
    let length = garden_with("P").len();
    let cases = [
        ("past the end of the text", vec![TextEdit::new(ByteOffset::new(length + 5)..ByteOffset::new(length + 9), "x")]),
        ("inverted", vec![TextEdit::new(ByteOffset::new(body() + 1)..ByteOffset::new(body()), "x")]),
        ("inside a character", vec![TextEdit::insert(ByteOffset::new(inside_a_character()), "x")]),
        ("overlapping", vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(6), "x"), TextEdit::new(ByteOffset::new(3)..ByteOffset::new(9), "y")]),
    ];

    for (case, edits) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let mut item_fixture = CompletionItemFixture::default();
        let item = item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed("Plane".to_owned()),
            insertion: Override::Fixed(CompletionInsertion::Complex),
            ..CompletionItemOverrides::default()
        });
        let service = Arc::new(FakeLanguageService::default());
        service.offer_completions(vec![item.clone()]);
        service.commit_item(item.id, edits, None);
        open_garden(&fixture, &service).expect("the file opens");
        fixture.type_text("P");

        // Act
        fixture.run("completion.commit", &[]);
        fixture.settle();

        // Assert
        assert_eq!(service.commit_calls().len(), 1, "case: {case}: the edits were asked for");
        assert_eq!(fixture.text(), garden_with("P"), "case: {case}: no edit is applied, not even part of them");
    }
}

#[test]
fn answer_description_when_the_list_was_closed_should_drop_the_answer() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(item_fixture.create_many(5));
    service.hold_descriptions();
    open_garden(&fixture, &service).expect("the file opens");
    fixture.type_text(".");
    fixture.wait_for_description();
    let asked = service.describe_calls().len();
    fixture.run("completion.close", &[]);

    // Act
    service.answer_description(0);
    fixture.settle();

    // Assert
    assert_eq!(asked, 1, "the selected item was described");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(fixture.text(), garden_with("."));
}
