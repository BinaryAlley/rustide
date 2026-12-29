//! Integration tests for Next Method and Previous Method (DOCWELL-056) and for Go To Last Edit Location with real editors (NAVHIST-043 to NAVHIST-045).

use std::{ops::Range, path::Path, sync::Arc};

use rustide_commands::{CommandId, CommandOutcome};
use rustide_editor::{NavigationMember, NavigationOutline, NavigationType, fixtures::FakeNavigationProvider};
use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_language::{Accessibility, CompletionItemKind};
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_user_interface::{CommandDispatcher, FileRename, GlobalActions};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// The command that goes to the next method.
const NEXT_METHOD: &str = "edit.next-method";

/// The command that goes to the previous method.
const PREVIOUS_METHOD: &str = "edit.previous-method";

/// The command that goes to the last edit.
const LAST_EDIT: &str = "edit.go-to-last-edit-location";

/// Two types with a property and three methods.
const BASKET: &str = "class Basket\n{\n    int Count { get; }\n    void Fill() { }\n    void Empty() { }\n}\nclass Shelf\n{\n    void Sort() { }\n}\n";

/// Returns whether `path` is a C# file.
fn is_csharp(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "cs")
}

/// Returns where the first `needle` begins in [`BASKET`].
#[expect(clippy::expect_used, reason = "a name that the sample does not have must fail the test that looks for it")]
fn place_of(needle: &str) -> usize {
    BASKET.find(needle).expect("the sample has the name")
}

/// Returns the range of the first `needle` in [`BASKET`].
fn range_of(needle: &str) -> Range<ByteOffset> {
    ByteOffset::new(place_of(needle))..ByteOffset::new(place_of(needle) + needle.len())
}

/// Returns the member of [`BASKET`] with this name.
fn member(name: &str, kind: CompletionItemKind) -> NavigationMember {
    NavigationMember {
        signature: name.to_owned(),
        name: name.to_owned(),
        kind,
        accessibility: Accessibility::Private,
        declaration: range_of(name),
        name_range: range_of(name),
    }
}

/// Returns the type of [`BASKET`] with this name and these members.
fn type_with(name: &str, declaration: &str, members: Vec<NavigationMember>) -> NavigationType {
    NavigationType {
        full_name: name.to_owned(),
        kind: CompletionItemKind::Class,
        accessibility: Accessibility::Internal,
        declaration: range_of(declaration),
        name: range_of(name),
        members,
    }
}

/// Returns the outline of [`BASKET`].
fn basket_outline(snapshot: &TextSnapshot) -> NavigationOutline {
    let in_basket =
        vec![member("Count", CompletionItemKind::Property), member("Fill", CompletionItemKind::Method), member("Empty", CompletionItemKind::Method)];
    let in_shelf = vec![member("Sort", CompletionItemKind::Method)];
    NavigationOutline::new(vec![type_with("Basket", "class Basket", in_basket), type_with("Shelf", "class Shelf", in_shelf)], snapshot)
}

/// Returns a fixture with [`BASKET`] open and its types and members known.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
fn basket() -> EditorFixture {
    let fixture = EditorFixture::new().expect("the shell starts");
    fixture.register_structure_provider(is_csharp, Arc::new(FakeNavigationProvider::new(basket_outline)));
    fixture.open("Basket.cs", BASKET).expect("the file opens");
    fixture.wait_for_structure();
    fixture
}

/// Puts the caret of the active document at `offset`.
fn put_caret(fixture: &EditorFixture, offset: usize) {
    let value = offset.to_string();
    fixture.run("editor.set-selection", &[("anchor", &value), ("head", &value)]);
}

/// Returns the selection of a caret at `offset`.
#[expect(clippy::expect_used, reason = "the sample is far shorter than what fits")]
fn caret_at(offset: usize) -> (u64, u64) {
    let offset = u64::try_from(offset).expect("the sample is short");
    (offset, offset)
}

/// Returns whether the command `id` can run.
fn is_enabled(fixture: &EditorFixture, id: &'static str) -> bool {
    fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
}

/// Covers DOCWELL-056: from method to method over the ends of the types, past the property, and no further than the last and the first one.
#[test]
fn run_when_there_are_methods_should_go_from_one_to_the_next_and_back() {
    // Arrange
    let fixture = basket();
    put_caret(&fixture, 0);

    for (command, names) in [(NEXT_METHOD, ["Fill", "Empty", "Sort"].as_slice()), (PREVIOUS_METHOD, ["Empty", "Fill"].as_slice())] {
        for name in names {
            // Act
            let outcome = fixture.run(command, &[]);

            // Assert
            assert_eq!((outcome, fixture.selection()), (CommandOutcome::Completed, caret_at(place_of(name))), "{command}: {name}");
        }
        let at_the_end = fixture.run(command, &[]);
        assert!(matches!(at_the_end, CommandOutcome::Failed { .. }), "{command}: {at_the_end:?}");
        assert_eq!(names.last().map(|name| caret_at(place_of(name))), Some(fixture.selection()), "{command}: the caret stays");
    }
}

/// Covers DOCWELL-056: from inside a method the previous one is the method itself.
#[test]
fn run_when_the_caret_is_inside_a_method_should_go_back_to_its_own_name() {
    // Arrange
    let fixture = basket();
    put_caret(&fixture, place_of("Empty() { }") + "Empty() { ".len());

    // Act
    fixture.run(PREVIOUS_METHOD, &[]);

    // Assert
    assert_eq!(fixture.selection(), caret_at(place_of("Empty")));
}

/// Covers DOCWELL-056: a file without known types and members.
#[test]
fn is_enabled_when_the_methods_are_not_known_should_be_false() {
    // Arrange
    let fixture = basket();
    let before = is_enabled(&fixture, NEXT_METHOD);

    // Act
    fixture.open("notes.txt", "one\n").expect("the file opens");
    fixture.wait_for_structure();

    // Assert
    assert_eq!((before, is_enabled(&fixture, NEXT_METHOD), is_enabled(&fixture, PREVIOUS_METHOD)), (true, false, false));
}

/// Covers NAVHIST-043 and NAVHIST-045: the command returns to the document that was edited and to the caret behind the edit, and Navigate Backward leads back.
#[test]
fn run_when_another_document_is_active_should_go_to_the_last_edit_and_let_the_user_return() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell starts");
    let edited = fixture.open("edited.txt", "one\ntwo\nthree\n").expect("the file opens");
    put_caret(&fixture, 4);
    fixture.run("editor.insert-text", &[("text", "x")]);
    put_caret(&fixture, 0);
    let other = fixture.open("other.txt", "other\n").expect("the file opens");
    put_caret(&fixture, 2);

    // Act
    let outcome = fixture.run(LAST_EDIT, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((fixture.active_path(), fixture.selection()), (Some(edited.to_string_lossy().into_owned()), caret_at(5)));
    let last_edit = fixture.navigation_history().get("lastEdit").cloned();
    assert_eq!(last_edit, Some(json!({ "path": edited.to_string_lossy(), "line": 2 })));
    fixture.run("view.navigate-backward", &[]);
    assert_eq!((fixture.active_path(), fixture.selection()), (Some(other.to_string_lossy().into_owned()), caret_at(2)));
}

/// Covers NAVHIST-044: without an edit, and once the edited document has closed, there is nowhere to go.
#[test]
fn is_enabled_when_nothing_was_edited_or_the_document_has_closed_should_be_false() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell starts");
    fixture.open("edited.txt", "one\n").expect("the file opens");
    let before = is_enabled(&fixture, LAST_EDIT);
    fixture.run("editor.insert-text", &[("text", "x")]);
    let after_edit = is_enabled(&fixture, LAST_EDIT);
    fixture.run("file.save", &[]);
    fixture.settle();

    // Act
    fixture.run("file.close", &[]);

    // Assert
    assert_eq!((before, after_edit, is_enabled(&fixture, LAST_EDIT)), (false, true, false));
    assert_eq!(fixture.navigation_history().get("lastEdit"), Some(&Value::Null));
}

/// Covers NAVHIST-044: the place moves with the text when a feature changes the document later, and goes with the document when its file gets another name.
#[test]
fn run_when_the_edited_document_was_changed_and_renamed_later_should_go_to_the_place_in_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell starts");
    let edited = fixture.open("edited.txt", "one\ntwo\nthree\n").expect("the file opens");
    put_caret(&fixture, 4);
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.run("file.save", &[]);
    fixture.settle();
    let version = Some(fixture.version());
    fixture.open("other.txt", "other\n").expect("the file opens");
    let renamed = edited.with_file_name("renamed.txt");
    let edits = vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "zero\n".to_owned() }];
    let files = vec![FileEdits { path: edited.to_string_lossy().into_owned(), version, text_hash: None, edits }];
    let rename = FileRename::new(edited, renamed.clone());
    let changing = fixture.context.update(|app| GlobalActions::change_files_and_rename(app, "Rename".into(), files, rename));
    let changed = fixture.context.foreground_executor().block_test(changing);
    fixture.settle();

    // Act
    let outcome = fixture.run(LAST_EDIT, &[]);

    // Assert
    assert_eq!((changed, outcome), (Ok(()), CommandOutcome::Completed));
    assert_eq!((fixture.active_path(), fixture.selection()), (Some(renamed.to_string_lossy().into_owned()), caret_at(10)));
    let last_edit = fixture.navigation_history().get("lastEdit").cloned();
    assert_eq!(last_edit, Some(json!({ "path": renamed.to_string_lossy(), "line": 3 })));
}
