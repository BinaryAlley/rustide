//! Integration tests for the Find Symbol Results window's look and mouse, with the window drawn in a dock area (GODEF-004, GODEF-014).

use std::{path::Path, sync::Arc};

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};
use rustide_commands::CommandOutcome;
use rustide_language::{DescriptionPart, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Returns a place in `path` with the declaration label `code`, selecting the name of column 7 through 10 on line 1.
fn location(path: &Path, code: &str) -> SymbolLocation {
    SymbolLocation {
        path: path.to_path_buf(),
        start_line: 1,
        start_column: 7,
        end_line: 1,
        end_column: 10,
        code: vec![DescriptionPart { text: code.to_owned(), classification: None }],
    }
}

/// Returns the state `symbol-results.window`, as automation reads it.
fn results_state(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null)
}

/// Covers GODEF-004, GODEF-014 and AGENTS.md rule 45: Go To Implementation draws its title, group heading and place rows in the bottom window, and a
/// double-click on a place opens it.
#[test]
fn render_when_go_to_implementation_finds_places_should_show_them_in_the_results_window_and_open_a_place_on_double_click() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let first = fixture.file("First.cs", "class One;\n").expect("the first file can be written");
    let second = fixture.file("Second.cs", "class Two;\n").expect("the second file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    service.set_symbol_name("ValueObject");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![location(&first, "class One"), location(&second, "class Two")]);
    let mut window = fixture.open_dock_window();

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    window.run_until_parked();
    let state = results_state(&fixture);
    let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let first_row = window.debug_bounds("symbol-results-row-1").expect("the first place row is drawn");
    let position = first_row.center();
    window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers: Modifiers::none(), click_count: 2, first_mouse: false });
    window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers: Modifiers::none(), click_count: 2 });
    window.run_until_parked();
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state.get("isShown"), Some(&json!(true)));
    assert_eq!(rows.len(), 3, "one heading and two places are drawn: {rows:?}");
    assert_eq!(rows.first().and_then(|row| row.get("code")), Some(&json!("Miscellaneous Files (2)")));
    assert_eq!(rows.get(1).and_then(|row| row.get("code")), Some(&json!("class One")));
    assert_eq!(rows.get(1).and_then(|row| row.get("file")), Some(&json!("First.cs")));
    assert_eq!(rows.get(1).and_then(|row| row.get("line")), Some(&json!("1")));
    assert_eq!(rows.get(1).and_then(|row| row.get("col")), Some(&json!("7")));
    assert_eq!(fixture.active_path(), Some(first.to_string_lossy().into_owned()), "the double-clicked place opens");
    assert_eq!(fixture.selection(), (6, 9), "the name One is selected");
}
