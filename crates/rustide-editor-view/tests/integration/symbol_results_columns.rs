//! Integration tests for the widths and the order of the columns of the Find Symbol Results window (GODEF-021, with LISTCOL-001 to LISTCOL-012). What every
//! list has in common is tested with the list itself.

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    StateRegistry,
    fixtures::{drag_column_line, drag_heading_before},
    show_tool_window,
};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Moves the column of the argument `column` before that of the argument `before`.
const MOVE_COLUMN: &str = "symbol-results.move-column";

/// Makes the column of the argument `column` as wide as the argument `width` says.
const SET_COLUMN_WIDTH: &str = "symbol-results.set-column-width";

/// Shows the results window, which is closed at first.
fn show_results(fixture: &mut EditorFixture) {
    let docking = fixture.docking.clone();
    let shown = fixture.context.update(|app| show_tool_window(&docking, rustide_user_interface::ToolWindowId::new("find-symbol-results"), app));
    assert_eq!(shown, Ok(()));
}

/// Returns the field `field` of the state of the window.
fn state(fixture: &EditorFixture, field: &str) -> Value {
    let whole = fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or_default();
    whole.get(field).cloned().unwrap_or_default()
}

/// Returns the ids of the columns as the state lists them.
fn columns(fixture: &EditorFixture) -> Vec<String> {
    let listed = state(fixture, "columns");
    listed.as_array().into_iter().flatten().filter_map(|column| column["column"].as_str()).map(str::to_owned).collect()
}

/// Covers GODEF-021, LISTCOL-001, LISTCOL-002 and LISTCOL-009: headings and lines can be dragged. Code stays the first column.
#[test]
fn headings_when_dragged_should_arrange_every_column_but_code() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let mut window = fixture.open_dock_window();
    show_results(&mut fixture);
    window.run_until_parked();
    let before = window.debug_bounds("symbol-results-heading-project").expect("the heading is drawn").size.width;

    // Act
    drag_heading_before(&mut window, "symbol-results", "project", "file");
    drag_heading_before(&mut window, "symbol-results", "line", "code");
    drag_heading_before(&mut window, "symbol-results", "code", "col");
    let wider = drag_column_line(&mut window, "symbol-results", "project", 25.0);

    // Assert
    assert_eq!(columns(&fixture), ["code", "line", "project", "file", "col", "path"]);
    assert!((wider - before - px(25.0)).abs() < px(1.0), "{before:?} became {wider:?}");
    assert_eq!(state(&fixture, "columnWidths").get("project"), Some(&json!(usize::from(wider.round()))));
}

/// Covers GODEF-021 and LISTCOL-011: the commands do the same as the mouse, without a window, and leave Code where it is.
#[test]
fn column_commands_when_run_should_arrange_every_column_but_code() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let done = [
        fixture.run(MOVE_COLUMN, &[("column", "path"), ("before", "file")]),
        fixture.run(SET_COLUMN_WIDTH, &[("column", "path"), ("width", "300")]),
        fixture.run(SET_COLUMN_WIDTH, &[("column", "code"), ("width", "400")]),
    ];
    let refused = [fixture.run(MOVE_COLUMN, &[("column", "code")]), fixture.run(MOVE_COLUMN, &[("column", "line"), ("before", "code")])];

    // Assert
    assert_eq!(done, [(); 3].map(|()| CommandOutcome::Completed));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if message.contains("code"))), "{refused:?}");
    assert_eq!(columns(&fixture), ["code", "path", "file", "line", "col", "project"]);
    let widths = state(&fixture, "columnWidths");
    assert_eq!((widths.get("path"), widths.get("code"), widths.get("line")), (Some(&json!(300)), Some(&json!(400)), Some(&json!(35))));
}
