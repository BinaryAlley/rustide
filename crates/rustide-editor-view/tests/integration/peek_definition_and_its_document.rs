//! Integration tests for what a peek view shares with the document that it is in (specs/editor/peek-definition.md), from the sweep of the finished
//! feature, for requirements that had no test: what cancels the request under way (PEEK-003), closing the document (PEEK-012), Esc with a selection in
//! the editor inside (PEEK-012), Undo and Redo, the keyboard and the commands that change text (PEEK-007), Go To Definition from the editor inside
//! (PEEK-013), the jump that promoting records (PEEK-011) and a definition on the first line of its file (PEEK-005).

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_language::SymbolRelation;
use rustide_text::ByteOffset;
use serde_json::{Value, json};

use crate::{
    peek_definition::{DEEPER, location, peek, peeking_fixture_on, peeking_shell_on, run_peek},
    peek_definition_followed_text::inside,
};

/// The text of the document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\nclass Other;\n";

/// Where the name `Deeper` is used in `Target.cs`, as the fixture writes it: on line 4.
const DEEPER_IN_TARGET: &str = "39";

/// Commands that change the text of a document in which `Deeper deeper;` is selected on line 4 of `Target.cs`, behind four spaces, with that text on the
/// clipboard.
const CHANGING_COMMANDS: [&str; 18] = [
    "editor.delete-backward",
    "edit.delete",
    "editor.delete-word-backward",
    "editor.delete-word-forward",
    "editor.new-line",
    "editor.indent",
    "editor.outdent",
    "edit.line-cut",
    "edit.line-delete",
    "edit.cut",
    "edit.paste",
    "edit.move-selected-lines-up",
    "edit.move-selected-lines-down",
    "edit.duplicate",
    "edit.line-open-above",
    "edit.line-open-below",
    "edit.make-uppercase",
    "edit.line-transpose",
];

/// Covers PEEK-003: closing the document that asked cancels the request under way, and its answer opens nothing afterwards.
#[test]
fn close_document_when_a_peek_request_is_under_way_should_cancel_the_request() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    service.hold_symbol_locations();
    fixture.run("edit.peek-definition", &[]);
    let was_under_way = service.symbol_location_calls().len() == 1 && !service.is_symbol_locations_cancelled(0);

    // Act
    let closed = fixture.run("window.close-document", &[("path", &use_path)]);
    service.answer_symbol_locations(0);
    fixture.settle();

    // Assert
    assert!(was_under_way, "the command asked the language service and waited");
    assert_eq!(closed, CommandOutcome::Completed);
    assert!(service.is_symbol_locations_cancelled(0), "PEEK-003: closing the document cancels its request");
    assert_eq!(fixture.active_path(), None, "nothing opened in place of the closed document");
}

/// Covers PEEK-003: Go To Definition in the same editor cancels the Peek Definition under way, and goes to the definition without opening a view.
#[test]
fn go_to_definition_when_a_peek_request_is_under_way_should_cancel_it_and_open_no_view() {
    // Arrange
    let (fixture, service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    service.hold_symbol_locations();
    fixture.run("edit.peek-definition", &[]);

    // Act
    let outcome = fixture.run("edit.go-to-definition", &[]);
    let is_cancelled = service.is_symbol_locations_cancelled(0);
    service.answer_symbol_locations(0);
    service.answer_symbol_locations(1);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(is_cancelled, "PEEK-003: Go To Definition cancels the Peek Definition under way");
    assert_eq!(fixture.active_path().as_deref(), target.to_str(), "Go To Definition took its own answer");
    fixture.run("file.open-file", &[("path", &use_path)]);
    assert_eq!(peek(&fixture), Value::Null, "the answer of the cancelled request opened no view");
}

/// Covers PEEK-003: Peek Definition in the same editor cancels the Go To Definition under way, and opens the view without going anywhere.
#[test]
fn peek_definition_when_a_go_to_definition_request_is_under_way_should_cancel_it_and_go_nowhere() {
    // Arrange
    let (fixture, service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path();
    service.hold_symbol_locations();
    fixture.run("edit.go-to-definition", &[]);

    // Act
    let outcome = fixture.run("edit.peek-definition", &[]);
    let is_cancelled = service.is_symbol_locations_cancelled(0);
    service.answer_symbol_locations(0);
    service.answer_symbol_locations(1);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(is_cancelled, "PEEK-003: Peek Definition cancels the Go To Definition under way");
    assert_eq!(fixture.active_path(), use_path, "the answer of the cancelled request went nowhere");
    assert_eq!(peek(&fixture)["entries"][0]["path"].as_str(), target.to_str(), "Peek Definition took its own answer");
}

/// Covers PEEK-012: closing the document closes its peek view, so the editor inside gives up the language document that it opened for its file.
#[test]
fn close_document_when_it_has_a_peek_view_should_close_the_view_with_the_language_document_of_the_editor_inside() {
    // Arrange
    let (fixture, service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    run_peek(&fixture);
    let of_the_editor_inside = service.opened_documents().iter().position(|(path, _)| *path == target).expect("the editor inside opened its file there");
    let was_open = !service.is_closed(of_the_editor_inside);

    // Act
    let closed = fixture.run("window.close-document", &[("path", &use_path)]);
    fixture.settle();

    // Assert
    assert!(was_open, "the editor inside had its language document");
    assert_eq!(closed, CommandOutcome::Completed);
    assert!(service.is_closed(of_the_editor_inside), "PEEK-012: nothing of the peek view outlives its document");
}

/// Covers PEEK-012: a selection in the editor inside does not keep Esc from closing the peek view.
#[test]
fn escape_when_the_editor_inside_has_a_selection_should_close_the_peek_view() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on(USE).expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "8")]);
    shell.draw();
    let selected = inside(&shell.fixture)["selection"].clone();

    // Act
    shell.window.simulate_keystrokes("escape");
    shell.draw();

    // Assert
    assert_eq!(selected, json!({ "anchor": 0, "head": 8 }), "the editor inside has a selection");
    assert_eq!(peek(&shell.fixture), Value::Null, "PEEK-012: Esc closes the view, whatever is selected in it");
}

/// Covers PEEK-007: Undo and Redo act on the document of the tab while the peek view has the keyboard, and the view stays.
#[test]
fn undo_and_redo_when_the_peek_view_has_the_keyboard_should_act_on_the_document_of_the_tab() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.run("editor.set-selection", &[("anchor", "13"), ("head", "13")]);
    run_peek(&fixture);
    let before = peek(&fixture);

    // Act
    let undone = fixture.run("edit.undo", &[]);
    let text_after_undo = fixture.text();
    let redone = fixture.run("edit.redo", &[]);

    // Assert
    assert_eq!(before["hasKeyboard"], json!(true), "the peek view has the keyboard: {before}");
    assert_eq!((undone, redone), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(text_after_undo, USE, "Undo took the typed letter out of the document of the tab");
    assert_eq!(fixture.text(), format!("x{USE}"), "Redo put it back");
    let after = peek(&fixture);
    assert_eq!((&after["entries"], &after["line"]), (&before["entries"], &before["line"]), "the peek view stays below its line: {after}");
    assert_eq!(after["editor"]["visibleText"], before["editor"]["visibleText"], "the text in the peek view is as it was");
}

/// Covers PEEK-007 and AGENTS.md rule 30: every command that changes text does nothing in the editor inside and does not look as if it had worked; the
/// text in the view, the file and the document stay as they are.
#[test]
fn text_changing_commands_when_the_peek_view_has_the_keyboard_should_fail_and_change_no_text() {
    for command in CHANGING_COMMANDS {
        // Arrange
        let (fixture, _service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
        run_peek(&fixture);
        fixture.run("editor.set-selection", &[("anchor", "38"), ("head", "52")]);
        fixture.run("edit.copy", &[]);
        let (before, on_disk) = (inside(&fixture), fs::read_to_string(&target).expect("the file is there"));

        // Act
        let outcome = fixture.run(command, &[]);
        fixture.settle();

        // Assert
        let after = inside(&fixture);
        assert_eq!(before["selection"], json!({ "anchor": 38, "head": 52 }), "{command}: the editor inside has the selection");
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: a command that does nothing does not look as if it had worked: {outcome:?}");
        assert_eq!((&after["version"], &after["visibleText"]), (&before["version"], &before["visibleText"]), "{command}: the text in the view stays");
        assert_eq!(fs::read_to_string(&target).expect("the file is there"), on_disk, "{command}: the file stays as it is");
        assert_eq!(fixture.text(), USE, "{command}: the document did not get the change either");
    }
}

/// Covers PEEK-007: letters typed on the keyboard while the peek view has it change neither the text in the view nor the document.
#[test]
fn typing_when_the_peek_view_has_the_keyboard_should_change_neither_the_view_nor_the_document() {
    // Arrange
    let (mut shell, _service, target) = peeking_shell_on(USE).expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    let (before, on_disk) = (peek(&shell.fixture), fs::read_to_string(&target).expect("the file is there"));

    // Act
    shell.window.simulate_input("typed ");
    shell.draw();

    // Assert
    let after = peek(&shell.fixture);
    assert_eq!(before["hasKeyboard"], json!(true), "the peek view has the keyboard: {before}");
    assert_eq!(after["editor"]["version"], before["editor"]["version"], "the text in the view is not changed: {after}");
    assert_eq!(after["editor"]["visibleText"], before["editor"]["visibleText"], "the text in the view stays: {after}");
    assert_eq!(fs::read_to_string(&target).expect("the file is there"), on_disk, "the file stays as it is");
    assert_eq!(shell.fixture.text(), USE, "the letters did not go to the document either");
}

/// Covers PEEK-013: Go To Definition run while the peek view has the keyboard asks about the caret of the editor inside, with the text of that editor,
/// and goes to the definition.
#[test]
fn go_to_definition_when_the_peek_view_has_the_keyboard_should_ask_about_the_caret_of_the_editor_inside() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let deeper = fixture.file("Deeper.cs", DEEPER).expect("the file can be written");
    run_peek(&fixture);
    fixture.run("editor.set-selection", &[("anchor", DEEPER_IN_TARGET), ("head", DEEPER_IN_TARGET)]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1, 7, 13)]);

    // Act
    let outcome = fixture.run("edit.go-to-definition", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let calls = service.symbol_location_calls();
    let asked = calls.last().expect("the command asked the language service");
    assert_eq!(calls.len(), 2, "one request of the document, one of the editor inside");
    assert!(asked.1.to_text().contains("Deeper deeper;"), "the request carries the text of the editor inside");
    assert_eq!((asked.2, asked.3), (ByteOffset::new(39), SymbolRelation::Definition), "and the caret of the editor inside");
    assert_eq!(fixture.active_path().as_deref(), deeper.to_str(), "Go To Definition went to the definition");
    assert_eq!(fixture.selection(), (12, 6), "GODEF-002: the name is selected there, with the caret at its start");
}

/// Covers PEEK-011: promoting is recorded in the navigation history as a jump, so Navigate Backward returns to the place that was peeked from.
#[test]
fn peek_promote_when_it_opens_the_file_should_record_a_jump_that_navigate_backward_takes_back() {
    // Arrange
    let (fixture, _service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path();
    run_peek(&fixture);

    // Act
    let promoted = fixture.run("editor.peek-promote", &[]);
    fixture.settle();
    let reached = fixture.active_path();
    let back = fixture.run("view.navigate-backward", &[]);
    fixture.settle();

    // Assert
    assert_eq!((promoted, back), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(reached.as_deref(), target.to_str(), "promoting opened the file of the definition");
    assert_eq!(fixture.active_path(), use_path, "PEEK-011: Navigate Backward returns to the document that was peeked from");
    assert_eq!(fixture.selection(), (12, 12), "at the caret that the peek view stood below");
}

/// Covers PEEK-005: a definition on the first line of its file is the first row of the editor inside.
#[test]
fn peek_definition_when_the_definition_is_on_the_first_line_should_show_it_as_the_first_row() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let deeper = fixture.file("Deeper.cs", DEEPER).expect("the file can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1, 7, 13)]);

    // Act
    let outcome = run_peek(&fixture);

    // Assert
    let shown = inside(&fixture);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown["firstVisibleLine"], json!(1), "there is no line above the definition to show: {shown}");
    assert_eq!(shown["caret"], json!({ "line": 1, "character": 7 }), "{shown}");
    assert!(shown["visibleText"].as_str().is_some_and(|text| text.starts_with("class Deeper;")), "{shown}");
}
