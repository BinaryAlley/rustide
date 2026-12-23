//! Integration tests for the text that the editor inside a peek view follows (specs/editor/peek-definition.md, PEEK-006, PEEK-008 and PEEK-017), from the
//! sweep of the finished feature: a change of the followed document that edits two places far apart, a tab that opens on the file of an editor inside
//! that was zoomed, and a language service that names the file of an open tab in another way than the tab does.

use std::sync::Arc;

use rustide_commands::CommandOutcome;
use rustide_language::{SymbolRelation, fixtures::FakeLanguageService};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{DEEPER, location, peek, peeking_fixture_on, run_peek},
};

/// The text of the document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\nclass Other;\n";

/// The text of a document that holds the definition it uses: `Target` is used at byte 12 of line 1 and declared on line 3, columns 7 to 13.
const USE_AND_TARGET: &str = "class Use { Target target; }\n// above\nclass Target {\n    int field;\n}\n// below\n";

/// Where the name `Target` begins in `Target.cs`, as the fixture writes it: on line 3, behind `class `.
const NAME_IN_TARGET: &str = "25";

/// Returns the state of the editor inside the peek view of the active document, or null without one.
pub(crate) fn inside(fixture: &EditorFixture) -> Value {
    peek(fixture).get("editor").cloned().unwrap_or(Value::Null)
}

/// Covers PEEK-006, PEEK-008 and PEEK-017. Defect: the editor inside takes a change of the followed document that edits two places as one replacement of
/// everything between them, so its caret and the bar beside the definition leave their lines when carets above and below the definition type at once.
#[test]
fn peek_view_when_carets_above_and_below_the_definition_type_at_once_should_keep_its_caret_and_its_bar_on_their_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let source = fixture.open("Use.cs", USE_AND_TARGET).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&source, 3, 7, 13)]);
    run_peek(&fixture);
    let before = inside(&fixture);
    fixture.run("editor.peek-switch-focus", &[]);
    let below = USE_AND_TARGET.find("// below").expect("the text has the line").to_string();
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    fixture.run("edit.insert-caret", &[("anchor", &below)]);

    // Act
    let typed = fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.settle();

    // Assert
    assert_eq!(typed, CommandOutcome::Completed);
    assert_eq!(fixture.text(), "xclass Use { Target target; }\n// above\nclass Target {\n    int field;\n}\nx// below\n", "both carets typed");
    let after = inside(&fixture);
    assert_eq!((&before["textFrom"], &before["caret"]), (&json!("document"), &json!({ "line": 3, "character": 7 })), "{before}");
    assert_eq!(after["caret"], before["caret"], "the caret of the editor inside stays in the name, which no edit touched: {after}");
    assert_eq!(after["definitionLines"], before["definitionLines"], "PEEK-008: the bar stays beside the definition: {after}");
    assert_eq!(after["firstVisibleLine"], before["firstVisibleLine"], "PEEK-006: the line at the top stays where it is: {after}");
    assert!(after["visibleText"].as_str().is_some_and(|text| text.starts_with("// above\nclass Target {\n    int field;\n}\nx// below")), "{after}");
}

/// Covers PEEK-006 and the edge cases of the editor inside that zooms by itself and of the document that is hidden behind another tab and shown again.
/// Defect: when a document tab opens on the file of the editor inside, the editor inside gets the text in a new model and falls back to 100 % zoom.
#[test]
fn peek_view_when_a_tab_opens_on_its_file_should_keep_the_zoom_of_the_editor_inside() {
    // Arrange
    let (fixture, _service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    run_peek(&fixture);
    fixture.run("editor.set-zoom", &[("percent", "150")]);
    let zoomed = inside(&fixture)["zoomPercent"].clone();

    // Act
    fixture.run("file.open-file", &[("path", &target.to_string_lossy())]);
    fixture.settle();
    fixture.run("file.open-file", &[("path", &use_path)]);
    fixture.settle();

    // Assert
    let following = inside(&fixture);
    assert_eq!(zoomed, json!(150), "the editor inside was zoomed");
    assert_eq!(following["textFrom"], json!("document"), "the editor inside shows the text of the tab: {following}");
    assert_eq!(following["zoomPercent"], json!(150), "the peek view is as it was, with the zoom that it was given: {following}");
}

/// Covers PEEK-006 and the edge case of the editor inside that zooms by itself. Defect: when the tab closes whose text the editor inside showed, the file
/// is read into a new model and the editor inside falls back to 100 % zoom.
#[test]
fn peek_view_when_the_tab_of_its_file_closes_should_keep_the_zoom_of_the_editor_inside() {
    // Arrange
    let (fixture, _service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    fixture.run("file.open-file", &[("path", &target.to_string_lossy())]);
    fixture.settle();
    fixture.run("file.open-file", &[("path", &use_path)]);
    run_peek(&fixture);
    let from_the_tab = inside(&fixture)["textFrom"].clone();
    fixture.run("editor.set-zoom", &[("percent", "150")]);

    // Act
    let closed = fixture.run("window.close-document", &[("path", &target.to_string_lossy())]);
    fixture.settle();

    // Assert
    let read_again = inside(&fixture);
    assert_eq!((closed, from_the_tab), (CommandOutcome::Completed, json!("document")));
    assert_eq!((&read_again["textFrom"], &read_again["status"]), (&json!("file"), &json!("ready")), "the file was read again: {read_again}");
    assert_eq!(read_again["zoomPercent"], json!(150), "the editor inside keeps the zoom that it was given: {read_again}");
}

/// Covers PEEK-006: the language service sees one document per file at any time, also while the peek views of two documents show the same file, and after
/// the view closes whose editor read the file first: the view that is left reads the file itself and keeps its caret.
#[test]
fn peek_definition_when_two_documents_peek_at_the_same_file_should_keep_one_language_document_for_it_when_the_first_view_closes() {
    // Arrange
    let (fixture, service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    let open_for_the_file = || {
        let opened = service.opened_documents();
        opened.iter().enumerate().filter(|(number, (path, _))| *path == target && !service.is_closed(*number)).count()
    };
    run_peek(&fixture);
    let with_one_view = open_for_the_file();
    fixture.open("Second.cs", USE).expect("the file opens");
    let second_path = fixture.active_path().expect("a document is active");
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    run_peek(&fixture);
    let (with_two_views, shared) = (open_for_the_file(), inside(&fixture));

    // Act
    fixture.run("file.open-file", &[("path", &use_path)]);
    let closed = fixture.run("editor.peek-close", &[]);
    fixture.settle();
    fixture.run("file.open-file", &[("path", &second_path)]);
    fixture.settle();

    // Assert
    assert_eq!((with_one_view, with_two_views), (1, 1), "PEEK-006: both views show the file through one language document");
    assert_eq!((closed, &shared["status"]), (CommandOutcome::Completed, &json!("ready")), "{shared}");
    let left = inside(&fixture);
    assert_eq!((&left["status"], &left["textFrom"]), (&json!("ready"), &json!("file")), "the view that is left read the file itself: {left}");
    assert_eq!((&left["caret"], &left["visibleText"]), (&shared["caret"], &shared["visibleText"]), "and shows what it showed: {left}");
    assert_eq!(open_for_the_file(), 1, "PEEK-006: the language service still has one document for the file");
}

/// Covers PEEK-006 and PEEK-010: the editor inside asks through the language document of the open document, with that document's version of the text, also
/// right after the document was changed behind another tab.
#[test]
fn peek_definition_when_run_inside_right_after_the_hidden_tab_of_the_file_changed_should_ask_about_the_text_as_it_is_now() {
    // Arrange
    let (fixture, service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    fixture.run("file.open-file", &[("path", &target.to_string_lossy())]);
    fixture.settle();
    fixture.run("file.open-file", &[("path", &use_path)]);
    run_peek(&fixture);
    let followed = inside(&fixture)["textFrom"].clone();
    let deeper = fixture.file("Deeper.cs", DEEPER).expect("the file can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1, 7, 13)]);
    let asked_before = service.symbol_location_calls().len();

    // Act
    let typed = fixture.run("editor.insert-text", &[("text", "// typed behind"), ("path", &target.to_string_lossy())]);
    let again = run_peek(&fixture);

    // Assert
    assert_eq!((followed, typed, again), (json!("document"), CommandOutcome::Completed, CommandOutcome::Completed));
    let calls = service.symbol_location_calls();
    assert_eq!(calls.len(), asked_before + 1, "the editor inside asked the language service");
    assert!(calls.last().is_some_and(|call| call.1.to_text().contains("// typed behind")), "about the text of the document as it is now");
    let view = peek(&fixture);
    assert_eq!(view["entries"].as_array().map(Vec::len), Some(2), "PEEK-010: the definition is added to the view: {view}");
}

/// Covers PEEK-006 for a hostile answer of the language service: the path of a file that is open in a tab, written through the folder above it. The editor
/// inside shows that document's text with its unsaved changes, and the language service keeps one document for the file.
#[test]
fn peek_definition_when_the_answer_names_the_file_of_an_open_tab_in_another_way_should_show_the_text_of_that_tab() {
    // Arrange
    let (fixture, service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    fixture.run("file.open-file", &[("path", &target.to_string_lossy())]);
    fixture.settle();
    fixture.run("editor.set-selection", &[("anchor", NAME_IN_TARGET), ("head", NAME_IN_TARGET)]);
    fixture.run("editor.insert-text", &[("text", "Unsaved")]);
    fixture.run("file.open-file", &[("path", &use_path)]);
    fixture.settle();
    let folder = target.parent().expect("the file is in a folder");
    let roundabout = folder.join("..").join(folder.file_name().expect("the folder has a name")).join("Target.cs");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&roundabout, 3, 7, 20)]);
    let opened_before = service.opened_documents().len();

    // Act
    let outcome = run_peek(&fixture);

    // Assert
    let shown = inside(&fixture);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown["status"], json!("ready"), "{shown}");
    assert_eq!(shown["textFrom"], json!("document"), "the file is open in a tab, however its path is written: {shown}");
    assert!(shown["visibleText"].as_str().is_some_and(|text| text.contains("class UnsavedTarget {")), "the unsaved text of the tab is shown: {shown}");
    assert_eq!(service.opened_documents().len(), opened_before, "PEEK-006: the language service keeps one document for the file");
}
