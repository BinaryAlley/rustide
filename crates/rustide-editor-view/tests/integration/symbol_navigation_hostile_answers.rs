//! Hostile-input tests for Go To Definition, Go To Base, Go To Implementation and the Find Symbol Results window (specs/editor/go-to-definition.md): answers
//! of a language service that no well-behaved one gives, such as places that are no place of the file, paths that name no file, thousands of places, and an
//! answer for a text that is no longer the document's.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_commands::CommandOutcome;
use rustide_language::{DescriptionPart, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::{StatePart, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// The text of the document that the commands run in.
const USE: &str = "class Use { Target target; }\n";

/// The text of the file that the places are in: on line 1 the name has a character of two UTF-16 code units, at columns 8 and 9.
const TARGET: &str = "class T𝄞rget;\nclass Next;\n";

/// How many places the huge answer holds.
const MANY: usize = 5_000;

/// Returns a place in `path` from `start` to `end`, each a line and a column, with `code` as its label.
fn place(path: &Path, start: (u32, u32), end: (u32, u32), code: &str) -> SymbolLocation {
    let code = vec![DescriptionPart { text: code.to_owned(), classification: None }];
    SymbolLocation { path: path.to_path_buf(), start_line: start.0, start_column: start.1, end_line: end.0, end_column: end.1, code }
}

/// Returns a shell with `Use.cs` open, whose language service is the one returned.
///
/// # Errors
///
/// Returns why the shell could not be set up or the file could not be opened.
fn shell_with_use_open() -> Result<(EditorFixture, Arc<FakeLanguageService>, PathBuf), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let source = fixture.open("Use.cs", USE)?;
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    Ok((fixture, service, source))
}

/// Returns the state of the open documents.
fn documents(fixture: &EditorFixture) -> Vec<Value> {
    let documents = fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or(Value::Null);
    documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the state of the open document at `path`, or null when it is not open.
fn document_at(fixture: &EditorFixture, path: &Path) -> Value {
    let path = json!(path.to_string_lossy());
    documents(fixture)
        .into_iter()
        .find(|document| document.get("path") == Some(&path))
        .and_then(|document| document.get("state").cloned())
        .unwrap_or(Value::Null)
}

/// Returns the state of the Find Symbol Results window, as automation reads it.
fn results_state(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null)
}

/// Returns the status bar text of `fixture`.
fn status_text(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
}

/// Covers GODEF-002, GODEF-006 and GODEF-013: a place that is no place of the file opens the file, and the caret stands in its text.
#[test]
fn go_to_definition_when_the_place_is_no_place_of_the_file_should_open_the_file_with_the_caret_in_its_text() {
    let cases = [
        ("line and column zero", (0, 0), (0, 0)),
        ("lines past the last one", (99, 99), (99, 105)),
        ("columns past the end of the line", (1, 500), (1, 600)),
        ("the end before the start", (2, 7), (1, 7)),
        ("a column inside a character of two code units", (1, 9), (1, 12)),
        ("the largest numbers", (u32::MAX, u32::MAX), (u32::MAX, u32::MAX)),
    ];

    for (case, start, end) in cases {
        // Arrange
        let (fixture, service, _) = shell_with_use_open().expect("the shell can be set up");
        let target = fixture.file("Target.cs", TARGET).expect("the target file can be written");
        service.set_symbol_locations(SymbolRelation::Definition, vec![place(&target, start, end, "")]);
        let length = u64::try_from(TARGET.len()).expect("the length of the text fits");

        // Act
        let outcome = fixture.run("edit.go-to-definition", &[]);
        fixture.settle();

        // Assert
        let (anchor, head) = fixture.selection();
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()), "case: {case}");
        assert_eq!((fixture.status().as_str(), fixture.text().as_str()), ("ready", TARGET), "case: {case}");
        assert!(anchor <= length && head <= length, "case: {case}: the selection {anchor} to {head} is in the text");
        let is_boundary = |offset: u64| usize::try_from(offset).is_ok_and(|offset| TARGET.is_char_boundary(offset));
        assert!(is_boundary(anchor) && is_boundary(head), "case: {case}: the selection {anchor} to {head} cuts no character");
    }
}

/// Covers GODEF-002 and GODEF-005: a place whose path names no file opens no document, moves nothing, and the status bar says something.
#[test]
fn go_to_definition_when_the_path_is_not_absolute_should_open_no_document_and_say_so() {
    let cases = [("a relative path", PathBuf::from("Target.cs")), ("no path at all", PathBuf::new()), ("a path above", PathBuf::from("..").join("Target.cs"))];

    for (case, path) in cases {
        // Arrange
        let (fixture, service, source) = shell_with_use_open().expect("the shell can be set up");
        service.set_symbol_locations(SymbolRelation::Definition, vec![place(&path, (1, 7), (1, 13), "")]);
        let status_before = status_text(&fixture);

        // Act
        let outcome = fixture.run("edit.go-to-definition", &[]);
        fixture.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(documents(&fixture).len(), 1, "case: {case}: no document opens");
        assert_eq!((fixture.active_path(), fixture.selection()), (Some(source.to_string_lossy().into_owned()), (12, 12)), "case: {case}");
        assert_ne!(status_text(&fixture), status_before, "case: {case}: the status bar says why nothing opened");
    }
}

/// Covers GODEF-002 and GODEF-006: a place in a file that cannot be read leaves the asking document as it is, whatever is shown for the file.
#[test]
fn go_to_definition_when_the_file_cannot_be_read_should_leave_the_asking_document_as_it_is() {
    // Arrange
    let (fixture, service, source) = shell_with_use_open().expect("the shell can be set up");
    let folder = source.parent().expect("the file is in a folder").to_path_buf();
    let cases = [
        ("a file that is not there", folder.join("Missing.cs")),
        ("a folder", folder.clone()),
        ("a path with a NUL character", PathBuf::from(format!("{}\0.cs", source.to_string_lossy()))),
        ("a path of 100,000 characters", folder.join(format!("{}.cs", "a".repeat(100_000)))),
    ];
    let version = fixture.version();

    for (case, path) in cases {
        // Arrange
        service.set_symbol_locations(SymbolRelation::Definition, vec![place(&path, (1, 7), (1, 13), "")]);
        fixture.run("file.open-file", &[("path", &source.to_string_lossy())]);

        // Act
        let outcome = fixture.run("edit.go-to-definition", &[]);
        fixture.settle();

        // Assert
        let asking = document_at(&fixture, &source);
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(asking.get("text"), Some(&json!(USE)), "case: {case}");
        assert_eq!((asking.get("status"), asking.get("version")), (Some(&json!("ready")), Some(&json!(version))), "case: {case}");
    }
}

/// Covers GODEF-005 and AGENTS.md rule 25: an answer to Go To Implementation for a text that is no longer the document's shows no results.
#[test]
fn go_to_implementation_when_the_text_changed_before_the_answer_should_show_no_results() {
    // Arrange
    let (fixture, service, _) = shell_with_use_open().expect("the shell can be set up");
    let target = fixture.file("Target.cs", TARGET).expect("the target file can be written");
    service.hold_symbol_locations();
    service.set_symbol_name("Target");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![place(&target, (1, 7), (1, 14), "class Target")]);
    fixture.run("edit.go-to-implementation", &[]);
    fixture.run("editor.insert-text", &[("text", "x")]);

    // Act
    service.answer_symbol_locations(0);
    fixture.settle();

    // Assert
    let state = results_state(&fixture);
    assert_eq!(state.get("isShown"), Some(&json!(false)), "{state}");
    assert_eq!((state.get("symbol"), state.get("locations")), (Some(&json!("")), Some(&json!([]))), "{state}");
    assert_eq!(state.get("tabTitle"), Some(&json!("Find Symbol Results")), "the window keeps the name it is registered with");
}

/// Covers GODEF-004, GODEF-014 and AGENTS.md rule 46: an answer with thousands of places lists every place in the state, in its groups and read in parts,
/// and the window draws only the rows in view.
#[test]
fn go_to_implementation_when_the_answer_holds_thousands_of_places_should_list_them_all_and_draw_only_the_rows_in_view() {
    // Arrange
    let (mut fixture, service, source) = shell_with_use_open().expect("the shell can be set up");
    let folder = source.parent().expect("the file is in a folder").to_path_buf();
    let places: Vec<SymbolLocation> = (0..MANY)
        .map(|number| {
            let line = u32::try_from(number).expect("the number of a place fits").saturating_add(1);
            place(&folder.join(format!("File{}.cs", number % 50)), (line, 7), (line, 13), &format!("class Shelf{number}"))
        })
        .collect();
    service.set_symbol_name("IShelf");
    service.set_symbol_locations(SymbolRelation::Implementation, places);
    let window = fixture.open_dock_window();

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    window.run_until_parked();

    // Assert
    let state = results_state(&fixture);
    let last = StatePart::new(Some(MANY - 1), None);
    let end = fixture.context.read(|app| StateRegistry::read_part(app, "symbol-results.window", last)).unwrap_or(Value::Null);
    let count_of = |field: &str| state.get(field).and_then(Value::as_array).map_or(0, Vec::len);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state.get("locationCount"), Some(&json!(MANY)));
    assert_eq!(state.pointer("/groups/0/count"), Some(&json!(MANY)));
    assert_eq!(end.pointer("/locations/0/code"), Some(&json!(format!("class Shelf{}", MANY - 1))), "the order of the answer is kept");
    assert_eq!(state.pointer("/rows/0/code"), Some(&json!(format!("Miscellaneous Files ({MANY})"))));
    assert!((2..MANY / 10).contains(&count_of("rows")), "only the rows in view are drawn: {} of {MANY}", count_of("rows"));
}

/// Covers GODEF-004, GODEF-014 and the edge cases of the code and of the symbol: a code without parts, one whose parts are empty, one with line breaks that
/// is far longer than a row, and a very long symbol with a quote are listed as they are, with the other columns as usual, and the window draws its rows.
#[test]
fn go_to_implementation_when_the_symbol_and_the_codes_are_no_usual_ones_should_list_them_as_they_are() {
    // Arrange
    let (mut fixture, service, source) = shell_with_use_open().expect("the shell can be set up");
    let long_code = format!("class Shelf\n{{\r\n{}", "a".repeat(100_000));
    let symbol = format!("It's{}", "y".repeat(10_000));
    let empty_part = DescriptionPart { text: String::new(), classification: None };
    let places = vec![
        SymbolLocation { code: Vec::new(), ..place(&source, (1, 7), (1, 10), "") },
        SymbolLocation { code: vec![empty_part.clone(), empty_part], ..place(&source, (1, 13), (1, 19), "") },
        place(&source, (1, 20), (1, 26), &long_code),
    ];
    service.set_symbol_name(&symbol);
    service.set_symbol_locations(SymbolRelation::Implementation, places);
    let window = fixture.open_dock_window();

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    window.run_until_parked();

    // Assert
    let state = results_state(&fixture);
    let of_place = |number: usize, field: &str| state.pointer(&format!("/locations/{number}/{field}")).cloned().unwrap_or(Value::Null);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state.get("tabTitle"), Some(&json!(format!("'{symbol}' implementations"))));
    assert_eq!(state.get("title"), Some(&json!(format!("'{symbol}' implementations - Entire solution"))));
    assert_eq!((of_place(0, "code"), of_place(1, "code"), of_place(2, "code")), (json!(""), json!(""), json!(long_code)));
    assert_eq!((of_place(0, "file"), of_place(0, "line"), of_place(0, "column")), (json!("Use.cs"), json!(1), json!(7)));
    assert_eq!((of_place(1, "file"), of_place(1, "line"), of_place(1, "column")), (json!("Use.cs"), json!(1), json!(13)));
    assert_eq!(state.get("rows").and_then(Value::as_array).map(Vec::len), Some(4), "the heading and the three places are drawn");
}

/// Covers GODEF-014: a place of the results whose path names no file cannot be opened; the command fails and moves nothing.
#[test]
fn symbol_results_open_when_the_path_of_the_place_is_not_absolute_should_fail_and_move_nothing() {
    let cases = [("a relative path", PathBuf::from("Target.cs")), ("no path at all", PathBuf::new())];

    for (case, path) in cases {
        // Arrange
        let (fixture, service, source) = shell_with_use_open().expect("the shell can be set up");
        service.set_symbol_name("Target");
        let found = place(&path, (1, 7), (1, 13), "class Target");
        service.set_symbol_locations(SymbolRelation::Implementation, vec![found.clone(), found]);
        fixture.run("edit.go-to-implementation", &[]);
        fixture.settle();

        // Act
        let outcome = fixture.run("symbol-results.open", &[("row", "0")]);
        fixture.settle();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {outcome:?}");
        assert_eq!(documents(&fixture).len(), 1, "case: {case}: no document opens");
        assert_eq!((fixture.active_path(), fixture.selection()), (Some(source.to_string_lossy().into_owned()), (12, 12)), "case: {case}");
    }
}
