//! Integration tests for the context menu of the results and for what it changes of their columns (FINDFILES-040, FINDFILES-074, FINDFILES-088).
//!
//! What the tests had to settle:
//!
//! - The state `find-in-files.results-window` has `contextMenu`, its rows as those of the Error List's window, and `isContextMenuOpen`. A row of a submenu and
//!   the row Lock column widths also say whether they have a check mark, `isChecked`.
//! - The commands [`TOGGLE_COLUMN`] and [`LOCK_WIDTHS`], and that a heading has the debug selector `find-results-heading-` and the id of its column.

use gpui::{Modifiers, MouseButton, Pixels, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    find_shell::{refusal, value_at},
    results_window::{place, results_of, searched, selected, three_lines},
    window_shell::{GROUP_BY, WindowShell, bounds_of, click, press, selector},
};

/// Shows or hides the column that the argument `column` names: `code`, `file`, `line`, `column`, `path` or `extension`.
pub(crate) const TOGGLE_COLUMN: &str = "find-in-files.toggle-column";

/// Switches Lock column widths on and off.
const LOCK_WIDTHS: &str = "find-in-files.lock-column-widths";

/// The columns that are there at first, from left to right, as the state names them.
const COLUMNS: [&str; 4] = ["code", "file", "line", "column"];

/// The menu and its submenu.
pub(crate) const MENUS: [&str; 2] = ["menu-0", "menu-1"];

/// Presses the right mouse button on the middle of the element with the debug selector `selector`.
pub(crate) fn right_click(window: &mut VisualTestContext, selector: &'static str) {
    let position = bounds_of(window, selector).center();
    window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
    window.simulate_mouse_up(position, MouseButton::Right, Modifiers::none());
    window.run_until_parked();
}

/// Returns the debug selector of the heading of `column`.
pub(crate) fn heading(column: &str) -> &'static str {
    selector(format!("find-results-heading-{column}"))
}

/// Returns the rows of the context menu.
pub(crate) fn menu_rows(windows: &WindowShell) -> Vec<Value> {
    windows.results_window("contextMenu").as_array().cloned().unwrap_or_default()
}

/// Returns the rows of the submenu `label`.
pub(crate) fn submenu_rows(windows: &WindowShell, label: &str) -> Vec<Value> {
    let rows = menu_rows(windows);
    let submenu = rows.iter().find(|row| value_at(row, "/label") == label);
    submenu.and_then(|row| value_at(row, "/rows").as_array()).cloned().unwrap_or_default()
}

/// Returns the labels of the rows of the submenu `label` that have a check mark.
pub(crate) fn checked(windows: &WindowShell, label: &str) -> Vec<String> {
    let rows = submenu_rows(windows, label);
    rows.iter().filter(|row| value_at(row, "/isChecked") == true).map(|row| value_at(row, "/label").as_str().unwrap_or_default().to_owned()).collect()
}

/// Returns whether Lock column widths has a check mark.
fn is_locked(windows: &WindowShell) -> Value {
    menu_rows(windows).iter().find(|row| value_at(row, "/label") == "Lock column widths").map_or(Value::Null, |row| value_at(row, "/isChecked").clone())
}

/// Returns the columns that the list has, as the state names them.
pub(crate) fn columns(windows: &WindowShell) -> Vec<String> {
    let listed = windows.results_window("columns");
    listed.as_array().into_iter().flatten().map(|column| value_at(column, "/column").as_str().unwrap_or_default().to_owned()).collect()
}

/// Returns the debug selector of the row `label` of `rows`, those of the menu at `depth`.
///
/// # Panics
///
/// Panics when there is no such row, which makes the test fail.
#[expect(clippy::expect_used, reason = "a row that is not in the menu must fail the test that clicks it")]
fn menu_row(rows: &[Value], depth: usize, label: &str) -> &'static str {
    let index = rows.iter().position(|row| value_at(row, "/label") == label).expect("the menu has no such row");
    selector(format!("menu-{depth}-row-{index}"))
}

/// Returns `labels` as [`checked`] returns them.
pub(crate) fn names(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|label| (*label).to_owned()).collect()
}

/// Opens the menu on the first result and clicks its row `label`.
fn choose(windows: &WindowShell, label: &str) {
    let mut main = windows.main.clone();
    right_click(&mut main, windows.result_row(0));
    click(&mut main, menu_row(&menu_rows(windows), 0, label));
    windows.shell.settle();
}

/// Opens the menu on the first result, then its submenu `submenu`, and clicks the row `label` there.
pub(crate) fn choose_in(windows: &WindowShell, submenu: &str, label: &str) {
    choose(windows, submenu);
    click(&mut windows.main.clone(), menu_row(&submenu_rows(windows, submenu), 1, label));
    windows.shell.settle();
}

/// Drags the line between the headings of Code and File `distance` pixels to the right, or to the left when that is negative, and returns how far it went.
fn drag_line(windows: &WindowShell, distance: f32) -> Pixels {
    let mut main = windows.main.clone();
    let before = bounds_of(&mut main, heading("file"));
    // The line is at the right edge of Code, where File begins. Nobody hits its one pixel, so it can be taken a little beside it too.
    let start = point(before.left() - px(2.0), before.center().y);
    main.simulate_mouse_move(start, None, Modifiers::none());
    main.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    for share in [0.2, 0.6, 1.0] {
        main.simulate_mouse_move(start + point(px(distance * share), px(0.0)), MouseButton::Left, Modifiers::none());
    }
    main.simulate_mouse_up(start + point(px(distance), px(0.0)), MouseButton::Left, Modifiers::none());
    windows.shell.settle();
    bounds_of(&mut main, heading("file")).left() - before.left()
}

/// Covers FINDFILES-040 and NOTDONE-006: the rows of the menu in their order, with their shortcuts, and those of its submenus. All of them work.
#[test]
fn context_menu_when_read_should_list_the_rows_of_the_spec() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");

    // Act
    let rows = menu_rows(&windows);

    // Assert
    let listed: Vec<Value> = rows.iter().map(|row| json!([row["kind"], row["label"], row["shortcut"], row["isImplemented"]])).collect();
    let separator = json!(["separator", null, null, null]);
    let expected = [
        json!(["submenu", "Show Columns", null, true]),
        json!(["submenu", "Grouping", null, true]),
        json!(["command", "Lock column widths", null, true]),
        separator.clone(),
        json!(["command", "Copy", "Ctrl+C", true]),
        separator,
        json!(["command", "Go To Previous Location", "Shift+F8", true]),
        json!(["command", "Go To Next Location", "F8", true]),
    ];
    assert_eq!(listed, expected);
    let labels = |submenu: &str| submenu_rows(&windows, submenu).iter().map(|row| row["label"].clone()).collect::<Vec<_>>();
    assert_eq!(labels("Show Columns"), ["Code", "File", "Line", "Column", "Path", "Extension"]);
    assert_eq!(labels("Grouping"), ["Path", "File", "Extension"]);
    assert_eq!((checked(&windows, "Show Columns"), checked(&windows, "Grouping")), (names(&["Code", "File", "Line", "Column"]), names(&["Path", "File"])));
    assert_eq!(is_locked(&windows), false);
}

/// Covers FINDFILES-040 and FINDFILES-074: a right click on a result selects it and opens the menu, and goes nowhere: no document opens. Esc closes the menu.
#[test]
fn right_click_when_on_a_result_should_select_it_without_going_there() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let is_open = |window: &mut VisualTestContext| (windows.results_window("isContextMenuOpen"), window.debug_bounds(MENUS[0]).is_some());
    let before = is_open(&mut main);

    // Act
    right_click(&mut main, windows.result_row(1));

    // Assert
    assert_eq!((before, is_open(&mut main)), ((json!(false), false), (json!(true), true)));
    assert_eq!((selected(&windows), windows.shell.active_document()), (vec![1], Value::Null));
    press(&mut main, "escape");
    assert_eq!((is_open(&mut main), selected(&windows)), ((json!(false), false), vec![1]));
    // The focus is in the list again, so that the arrow keys work there.
    press(&mut main, "up");
    assert_eq!(selected(&windows), [0]);
}

/// Covers FINDFILES-074: with a document open, a right click on another result leaves the caret where it is, and Copy in the menu copies that result.
#[test]
fn copy_row_when_clicked_should_copy_the_result_under_the_pointer() {
    // Arrange
    let (windows, files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    click(&mut main, windows.result_row(0));
    let before = place(&windows);

    // Act
    right_click(&mut main, windows.result_row(2));
    click(&mut main, menu_row(&menu_rows(&windows), 0, "Copy"));
    windows.shell.settle();

    // Assert
    let copied = windows.shell.context.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied, Some(format!("{}(1):Total", files.path("Shop/Library/Price.cs").display())));
    assert_eq!((place(&windows), windows.results_window("isContextMenuOpen")), (before, json!(false)));
}

/// Covers FINDFILES-040: the last two rows go to the next and the previous result from the one under the pointer.
#[test]
fn location_rows_when_clicked_should_go_on_from_the_selected_result() {
    for (label, expected) in [("Go To Next Location", ("Cart.cs", 4)), ("Go To Previous Location", ("Price.cs", 1))] {
        // Arrange
        let (windows, _files) = searched().expect("the shell can be set up");

        // Act
        choose(&windows, label);

        // Assert
        assert_eq!(place(&windows), (expected.0.to_owned(), json!(expected.1)), "{label}");
    }
}

/// Covers FINDFILES-032, FINDFILES-040 and FINDFILES-088: Grouping has the check marks of the levels that are on, also when the box in the toolbar chose them,
/// and a click on a row switches its level.
#[test]
fn grouping_when_a_row_is_clicked_should_switch_that_level() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");

    // Act
    for level in ["Path", "File"] {
        choose_in(&windows, "Grouping", level);
    }

    // Assert
    assert_eq!((windows.results_window("grouping"), windows.rows().len()), (json!("none"), 3));
    assert_eq!(checked(&windows, "Grouping"), Vec::<String>::new());
    windows.shell.run(GROUP_BY, &[("grouping", "path")]);
    assert_eq!(checked(&windows, "Grouping"), ["Path"]);
}

/// Covers FINDFILES-040 and FINDFILES-074: in List View the menu has neither Show Columns nor Grouping, and Copy only while a row is selected. No separator is
/// left over.
#[test]
fn context_menu_when_list_view_is_on_should_leave_out_what_it_has_not() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.run("find-in-files.list-view", &[]);
    let labels = || -> Vec<Value> { menu_rows(&windows).iter().map(|row| row["label"].clone()).collect() };

    // Act
    let without_selection = labels();
    click(&mut main, windows.result_row(1));
    let with_selection = labels();

    // Assert
    let shown = |rows: &[Value]| rows.iter().filter(|label| !label.is_null()).cloned().collect::<Vec<_>>();
    assert_eq!(shown(&without_selection), ["Lock column widths", "Go To Previous Location", "Go To Next Location"]);
    assert_eq!(shown(&with_selection), ["Lock column widths", "Copy", "Go To Previous Location", "Go To Next Location"]);
    for rows in [without_selection, with_selection] {
        let is_tidy = rows.windows(2).all(|pair| !(pair[0].is_null() && pair[1].is_null()));
        assert!(is_tidy && rows.first().is_some_and(Value::is_string) && rows.last().is_some_and(Value::is_string), "{rows:?}");
    }
}

/// Covers FINDFILES-040 and FINDFILES-074: a column without its check mark is gone from the list, and a second click brings it back to its place.
#[test]
fn show_columns_when_a_row_is_clicked_should_hide_the_column_and_show_it_again() {
    for (column, label) in [("code", "Code"), ("file", "File"), ("line", "Line"), ("column", "Column")] {
        // Arrange
        let (windows, _files) = searched().expect("the shell can be set up");
        let mut main = windows.main.clone();
        let others: Vec<&str> = COLUMNS.into_iter().filter(|other| *other != column).collect();

        // Act
        choose_in(&windows, "Show Columns", label);
        let while_hidden = (columns(&windows), main.debug_bounds(heading(column)).is_some(), checked(&windows, "Show Columns").len());
        let cells = COLUMNS.map(|shown| (shown, main.debug_bounds(selector(format!("{}-{shown}", windows.result_row(0))))));
        let headings = others.iter().map(|shown| bounds_of(&mut main, heading(shown))).collect::<Vec<_>>();
        choose_in(&windows, "Show Columns", label);

        // Assert
        let drawn: Vec<_> = cells.into_iter().filter_map(|(shown, bounds)| Some((shown, bounds?))).collect();
        assert_eq!(drawn.iter().map(|(shown, _)| *shown).collect::<Vec<_>>(), others, "the cells of a row without {column}");
        assert!(drawn.iter().zip(&headings).all(|((_, cell), above)| cell.left() >= above.left() && cell.right() <= above.right()), "{drawn:?}, {headings:?}");
        assert_eq!(while_hidden, (others.iter().map(|other| (*other).to_owned()).collect(), false, 3), "{column}");
        assert_eq!((columns(&windows).as_slice(), checked(&windows, "Show Columns").len()), (&COLUMNS.map(str::to_owned)[..], 4), "{column}");
        let edges = COLUMNS.map(|shown| bounds_of(&mut main, heading(shown)).left());
        assert!(edges.is_sorted(), "{column}: {edges:?}");
    }
}

/// Covers FINDFILES-074: with all other columns hidden Code takes their room, and the rows still work.
#[test]
fn toggle_column_when_only_code_is_left_should_give_it_the_whole_width() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let before = bounds_of(&mut main, heading("code")).size.width;

    // Act
    let outcomes = ["file", "line", "column"].map(|column| windows.shell.run(TOGGLE_COLUMN, &[("column", column)]));

    // Assert
    assert_eq!(outcomes, [(); 3].map(|()| CommandOutcome::Completed));
    assert_eq!(columns(&windows), ["code"]);
    assert!(bounds_of(&mut main, heading("code")).size.width > before);
    click(&mut main, windows.result_row(1));
    assert_eq!((place(&windows), results_of(&windows).len()), (("Cart.cs".to_owned(), json!(4)), 3));
}

/// Covers FINDFILES-074: the command refuses a column that does not exist. All rows can be used, that of Code too.
#[test]
fn toggle_column_when_it_is_unknown_should_refuse_and_change_nothing() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");

    for arguments in [&[("column", "project")][..], &[("column", "")], &[]] {
        // Act
        let outcome = windows.shell.run(TOGGLE_COLUMN, arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{arguments:?}: {outcome:?}");
        assert_eq!(columns(&windows), COLUMNS, "{arguments:?}");
    }
    let enabled: Vec<Value> = submenu_rows(&windows, "Show Columns").iter().map(|row| row["isEnabled"].clone()).collect();
    assert_eq!(enabled, [true; 6]);
}

/// Covers FINDFILES-040 and FINDFILES-074: the line between two headings can be dragged, and with Lock column widths it cannot.
#[test]
fn lock_column_widths_when_clicked_should_keep_the_columns_from_being_dragged() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let while_free = drag_line(&windows, -80.0);

    // Act
    choose(&windows, "Lock column widths");
    let (locked, while_locked) = (is_locked(&windows), drag_line(&windows, -80.0));
    choose(&windows, "Lock column widths");
    let free_again = drag_line(&windows, 40.0);

    // Assert
    assert!((while_free + px(80.0)).abs() < px(3.0), "the line went {while_free:?}");
    assert_eq!((locked, while_locked), (json!(true), px(0.0)));
    assert_eq!(is_locked(&windows), false);
    assert!((free_again - px(40.0)).abs() < px(3.0), "the line went {free_again:?}");
}

/// Covers FINDFILES-074 and FINDFILES-088: a column that is dragged far is still there with all the others, whatever the direction. The others keep their
/// widths.
#[test]
fn column_when_dragged_far_should_stay_in_the_list_with_the_others() {
    for distance in [-5_000.0, 5_000.0] {
        // Arrange
        let (windows, _files) = searched().expect("the shell can be set up");
        let mut main = windows.main.clone();
        let others = ["file", "line", "column"];
        let before = others.map(|column| bounds_of(&mut main, heading(column)).size.width);

        // Act
        let moved = drag_line(&windows, distance);

        // Assert
        assert!(moved.abs() > px(10.0) && (f32::from(moved) > 0.0) == (distance > 0.0), "{distance} moved the line by {moved:?}");
        assert!(bounds_of(&mut main, heading("code")).size.width > px(0.0), "Code has no width after {distance}");
        assert_eq!(others.map(|column| bounds_of(&mut main, heading(column)).size.width), before, "{distance}");
        assert_eq!(columns(&windows), COLUMNS, "{distance}");
    }
}

/// Covers FINDFILES-074 and ADR 0004: the columns that are shown and the lock are there after a restart.
#[test]
fn columns_when_rustide_is_started_again_should_be_as_they_were() {
    // Arrange
    let files = three_lines();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let windows = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    windows.shell.run(TOGGLE_COLUMN, &[("column", "line")]);
    windows.shell.run(LOCK_WIDTHS, &[]);
    drop(windows);

    // Act
    let restarted = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    restarted.shell.find("Total", &[]);

    // Assert
    assert_eq!((columns(&restarted), is_locked(&restarted)), (vec!["code".to_owned(), "file".to_owned(), "column".to_owned()], json!(true)));
    assert_eq!(drag_line(&restarted, -80.0), px(0.0));
}

/// Covers FINDFILES-040: a heading opens the same menu, where the rows that need a result are disabled while none is selected, and selects nothing.
#[test]
fn right_click_when_on_a_heading_should_open_the_menu_and_select_nothing() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();

    // Act
    right_click(&mut main, heading("file"));

    // Assert
    assert!(main.debug_bounds(MENUS[0]).is_some() && main.debug_bounds(MENUS[1]).is_none());
    assert_eq!((windows.results_window("isContextMenuOpen"), selected(&windows)), (json!(true), Vec::new()));
    let enabled = |label: &str| menu_rows(&windows).iter().find(|row| row["label"] == label).map(|row| row["isEnabled"].clone());
    let enabled = ["Copy", "Go To Previous Location", "Go To Next Location"].map(enabled);
    assert_eq!(enabled, [Some(json!(false)), Some(json!(true)), Some(json!(true))]);
}

/// Covers FINDFILES-040 and CTXMENU-010: Shift+F10 and the menu key open the menu for the selected result.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_be_for_the_selected_result() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let (windows, _files) = searched().expect("the shell can be set up");
        let mut main = windows.main.clone();
        right_click(&mut main, windows.result_row(1));
        press(&mut main, "escape");
        let before = windows.results_window("isContextMenuOpen");

        // Act
        press(&mut main, key);

        // Assert
        let is_drawn = main.debug_bounds(MENUS[0]).is_some();
        let after = windows.results_window("isContextMenuOpen");
        assert_eq!((before, after, is_drawn, selected(&windows)), (json!(false), json!(true), true, vec![1]), "case: {key}");
    }
}
