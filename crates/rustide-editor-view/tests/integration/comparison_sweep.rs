//! Tests of the sweep of comparisons for undoing a difference, for the versions that an action names, and for what a comparison does not show (COMPARE-038,
//! COMPARE-082, COMPARE-086).

use std::sync::Arc;

use gpui::Entity;
use rustide_commands::{CommandArguments, CommandId};
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{ChosenDifference, ComparisonDocument};
use rustide_text::ComparedSide;
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::Value;

use crate::{
    comparison_document::{compare, side},
    editor_fixture::EditorFixture,
};

/// Returns the state of the active comparison.
fn told(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default()
}

/// Returns the arguments for the difference number `index` as `state` tells it, with the versions of both texts.
fn arguments_from(state: &Value, index: usize) -> CommandArguments {
    let version = |side: &str| state.get(side).and_then(|text| text.get("snapshotVersion")).cloned().unwrap_or_default().to_string();
    CommandArguments::default().with("index", index.to_string()).with("leftVersion", version("left")).with("rightVersion", version("right"))
}

/// Returns what an action with `arguments` acts on in `comparison`.
fn chosen(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>, arguments: &CommandArguments) -> Result<ChosenDifference, String> {
    fixture.context.read(|app| comparison.read(app).chosen_difference(arguments, "undone", app))
}

/// Covers COMPARE-082: in a file with different line endings the undone line has the one that it had, so that the text is that of the left side again.
#[test]
fn take_left_lines_when_the_line_endings_are_mixed_should_bring_the_left_text_back() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let earlier = "one\r\ntwo\nthree\nfour\n";
    let (_, comparison) = compare(&fixture, earlier, "one\r\ntwo\nTHREE\nfour\n").expect("the comparison opens");
    let difference = chosen(&fixture, &comparison, &arguments_from(&told(&fixture), 0)).expect("the difference is there");

    // Act
    let undone = fixture.context.update(|app| comparison.update(app, |view, context| view.take_left_lines(&difference, "Undo Change", context)));

    // Assert
    assert_eq!(undone, Ok(()));
    assert_eq!(side(&fixture, &comparison, ComparedSide::Right).map(|(text, _, _)| text).as_deref(), Ok(earlier));
}

/// Covers COMPARE-086: when the changes of the document were given up and others were made, the versions from before name no text any more.
#[test]
fn chosen_difference_when_the_document_was_read_again_and_edited_should_refuse_the_versions_from_before() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (file, comparison) = compare(&fixture, "one\ntwo old\n", "one\ntwo new\n").expect("the comparison opens");
    fixture.type_text("a");
    fixture.wait_for_structure();
    let before = told(&fixture);
    let closed = fixture.context.update(|app| fixture.documents.update(app, |documents, context| documents.close(&file, context)));
    fixture.wait_for_structure();
    fixture.type_text("b");
    fixture.wait_for_structure();

    // Act
    let found = chosen(&fixture, &comparison, &arguments_from(&before, 0));

    // Assert
    assert_eq!(closed, Ok(()));
    let texts = side(&fixture, &comparison, ComparedSide::Right).map(|(text, _, _)| text);
    assert!(found.is_err(), "the versions of a text with \"a\" are taken for {texts:?}");
}

/// Covers COMPARE-086 and COMPARE-101: whoever reads the differences while the texts are compared anew never acts on another difference than the one that was
/// read, because the numbers are others afterwards.
#[test]
fn chosen_difference_when_it_was_read_while_comparing_should_never_be_another_one() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, "one\ntwo\nthree\nfour old\n", "one\ntwo\nthree\nfour new\n").expect("the comparison opens");
    fixture.run("edit.go-to-line", &[("line", "1")]);
    fixture.wait_for_structure();
    let typing = CommandArguments::default().with("text", "x");
    fixture.context.update(|app| CommandDispatcher::run(CommandId::new("editor.insert-text"), &typing, app));
    let read = told(&fixture);
    fixture.wait_for_structure();

    // Act
    let found = chosen(&fixture, &comparison, &arguments_from(&read, 0));

    // Assert
    let read_line = read.pointer("/differences/0/right/firstLine").and_then(Value::as_u64);
    let found_line = found.ok().and_then(|difference| u64::try_from(difference.part.right_lines.start.get() + 1).ok());
    assert_eq!(read.get("isComputing"), Some(&Value::Bool(true)), "{read}");
    assert_eq!(read_line, Some(4), "{read}");
    assert!(found_line.is_none_or(|line| Some(line) == read_line), "read at line {read_line:?}, acted on at line {found_line:?}");
}

/// Covers COMPARE-038: nothing can be collapsed on either side, and what the document's own tab has is no matter of the comparison.
#[test]
fn toggle_outlining_when_run_in_a_comparison_should_hide_no_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_structure_provider(|_| true, Arc::new(FakeStructureProvider));
    let block = "class Cart\n{\n    void Add()\n    {\n    }\n}\n";
    let (_, comparison) = compare(&fixture, block, &format!("{block}// new\n")).expect("the comparison opens");
    fixture.wait_for_structure();
    let heights = || [ComparedSide::Left, ComparedSide::Right].map(|each| side(&fixture, &comparison, each).map(|(_, _, height)| height));
    let before = heights();

    // Act
    fixture.run("edit.toggle-all-outlining", &[]);
    fixture.wait_for_structure();

    // Assert
    assert!(before.iter().all(Result::is_ok), "{before:?}");
    assert_eq!(heights(), before);
}
