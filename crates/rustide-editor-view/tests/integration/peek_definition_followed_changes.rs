//! Integration tests for what the editor inside a peek view keeps while the text that it shows changes (specs/editor/peek-definition.md, PEEK-006, PEEK-008
//! and PEEK-017): changes of the followed document that edit places far apart at once, such as replacing every match and undoing several steps.

use std::sync::Arc;

use rustide_commands::CommandOutcome;
use rustide_language::{SymbolRelation, fixtures::FakeLanguageService};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{location, run_peek},
    peek_definition_followed_text::inside,
    prepared_changes::{entry, replacing_all},
};

/// The text of a document that holds the definition it uses, with the word that the tests replace above and below it: `Target` is used at byte 12 of line 1
/// and declared on line 3, columns 7 to 13.
const CART_AND_TARGET: &str = "class Use { Target target; } // cart\n// above\nclass Target {\n    int field;\n}\n// below cart\n";

/// Returns a fixture whose document holds `text` and has a peek view on the definition of `Target` in that same text, with the keyboard back in the
/// document, and the state of the editor inside.
///
/// # Errors
///
/// Returns why the shell could not be set up or the file could not be opened.
fn peeking_at_its_own_text(text: &str) -> Result<(EditorFixture, Value), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let source = fixture.open("Use.cs", text)?;
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&source, 3, 7, 13)]);
    run_peek(&fixture);
    let shown = inside(&fixture);
    fixture.run("editor.peek-switch-focus", &[]);
    Ok((fixture, shown))
}

/// Covers PEEK-006, PEEK-008 and PEEK-017: replacing every match is one change of the document that edits many places, and the editor inside follows each
/// of them by itself.
#[test]
fn peek_view_when_matches_above_and_below_the_definition_are_replaced_at_once_should_keep_its_caret_and_its_bar_on_their_lines() {
    // Arrange
    let (fixture, before) = peeking_at_its_own_text(CART_AND_TARGET).expect("the fixture can be set up");
    let document = entry(&fixture).expect("a document is open");
    let change = replacing_all(&fixture, &document, "wagon").expect("the edits fit");

    // Act
    let made = fixture.context.update(|app| document.put_change(change, "Replace All".into(), app));
    fixture.settle();

    // Assert
    assert!(made.is_ok_and(|step| step.is_some()));
    assert_eq!(fixture.text(), CART_AND_TARGET.replace("cart", "wagon"), "both matches were replaced");
    let after = inside(&fixture);
    assert_eq!((&before["textFrom"], &before["caret"]), (&json!("document"), &json!({ "line": 3, "character": 7 })), "{before}");
    assert_eq!(after["caret"], before["caret"], "the caret of the editor inside stays in the name, which no edit touched: {after}");
    assert_eq!(after["definitionLines"], before["definitionLines"], "PEEK-008: the bar stays beside the definition: {after}");
    assert_eq!(after["firstVisibleLine"], before["firstVisibleLine"], "PEEK-006: the line at the top stays where it is: {after}");
    assert!(after["visibleText"].as_str().is_some_and(|text| text.starts_with("// above\nclass Target {\n    int field;\n}\n// below wagon")), "{after}");
}

/// Covers PEEK-006, PEEK-008 and PEEK-017: undoing several steps at once is one change of the document that edits the places of all of them, and the
/// editor inside follows each of them by itself.
#[test]
fn peek_view_when_steps_above_and_below_the_definition_are_undone_at_once_should_keep_its_caret_and_its_bar_on_their_lines() {
    // Arrange
    let (fixture, before) = peeking_at_its_own_text(CART_AND_TARGET).expect("the fixture can be set up");
    let below = (CART_AND_TARGET.find("// below").expect("the text has the line") + 1).to_string();
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.run("editor.set-selection", &[("anchor", &below), ("head", &below)]);
    fixture.run("editor.insert-text", &[("text", "y")]);
    fixture.settle();
    let typed = fixture.text();

    // Act
    let undone = fixture.run("edit.undo-steps", &[("count", "2")]);
    fixture.settle();

    // Assert
    assert_eq!(undone, CommandOutcome::Completed);
    assert_eq!(typed, format!("x{}", CART_AND_TARGET.replace("// below", "y// below")), "two steps were typed, above and below the definition");
    assert_eq!(fixture.text(), CART_AND_TARGET, "both steps were undone");
    let after = inside(&fixture);
    assert_eq!((&before["textFrom"], &before["caret"]), (&json!("document"), &json!({ "line": 3, "character": 7 })), "{before}");
    assert_eq!(after["caret"], before["caret"], "the caret of the editor inside stays in the name, which no edit touched: {after}");
    assert_eq!(after["definitionLines"], before["definitionLines"], "PEEK-008: the bar stays beside the definition: {after}");
    assert_eq!(after["firstVisibleLine"], before["firstVisibleLine"], "PEEK-006: the line at the top stays where it is: {after}");
    assert_eq!(after["visibleText"], before["visibleText"], "the editor inside shows the text as it was: {after}");
}
