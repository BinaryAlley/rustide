//! Integration tests for the columns of the results: Path and Extension, hiding any of them, and their widths (FINDFILES-040, FINDFILES-074, FINDFILES-088).
//! The menu itself is tested in `results_menu.rs`. What the tests had to settle: the rows of the state have the new columns as `path` and `extension`.

use gpui::{Modifiers, MouseButton, Pixels, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::value_at,
    list_view_text::{SIDE_BAR, scroll},
    results_menu::{MENUS, TOGGLE_COLUMN, choose_in, columns, heading, menu_rows, right_click},
    results_window::{place, results_of, searched, three_lines},
    window_shell::{GROUP_BY, ROWS, WindowShell, bounds_of, click, press, selector},
};

/// The columns from left to right, those that are hidden at first included.
const ALL_COLUMNS: [&str; 6] = ["code", "file", "line", "column", "path", "extension"];

/// The columns that are there at first.
const FIRST_COLUMNS: [&str; 4] = ["code", "file", "line", "column"];

/// Shows or hides the column `column`.
fn toggle(windows: &WindowShell, column: &str) {
    let outcome = windows.shell.run(TOGGLE_COLUMN, &[("column", column)]);
    assert_eq!(outcome, CommandOutcome::Completed, "{column}");
}

/// Returns the shell of [`searched`] with all six columns, and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn with_all_columns() -> Result<(WindowShell, SolutionOnDisk), String> {
    let (windows, files) = searched()?;
    for column in ["path", "extension"] {
        toggle(&windows, column);
    }
    if columns(&windows) == ALL_COLUMNS { Ok((windows, files)) } else { Err(format!("the columns are {:?}", columns(&windows))) }
}

/// Returns the left edge and the width of the heading of each of `shown`.
fn places(window: &mut VisualTestContext, shown: &[&str]) -> Vec<(Pixels, Pixels)> {
    let bounds = shown.iter().map(|column| bounds_of(window, heading(column)));
    bounds.map(|place| (place.left(), place.size.width)).collect()
}

/// Drags the line at the right edge of the heading of `column` by `distance` pixels, to the left when that is negative.
fn drag(windows: &WindowShell, column: &str, distance: f32) {
    let mut main = windows.main.clone();
    let before = bounds_of(&mut main, heading(column));
    let start = point(before.right() - px(2.0), before.center().y);
    main.simulate_mouse_move(start, None, Modifiers::none());
    main.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    for share in [0.2, 0.6, 1.0] {
        main.simulate_mouse_move(start + point(px(distance * share), px(0.0)), MouseButton::Left, Modifiers::none());
    }
    main.simulate_mouse_up(start + point(px(distance), px(0.0)), MouseButton::Left, Modifiers::none());
    windows.shell.settle();
}

/// Returns whether `actual` is `expected`, but for rounding.
fn is_about(actual: Pixels, expected: Pixels) -> bool {
    (actual - expected).abs() < px(1.0)
}

/// Covers FINDFILES-074, FINDFILES-088 and the measurements: Path stands behind Col with the folder of the file, and Extension behind it as the file has it,
/// with nothing for a file without one. They have their places whichever is shown first, and Code gives them its room.
#[test]
fn toggle_column_when_it_is_path_or_extension_should_show_it_behind_the_others() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.Designer.CS", "Shop/Library/LICENSE"];
    for name in names {
        files.write(name, "Total\n");
    }
    files.add_project("App", &names);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.shell.find("Total", &[]);
    let mut main = windows.main.clone();
    let (at_first, code_before) = (columns(&windows), bounds_of(&mut main, heading("code")).size.width);

    // Act
    toggle(&windows, "extension");
    let with_one = columns(&windows);
    toggle(&windows, "path");

    // Assert
    assert_eq!(
        (at_first.as_slice(), with_one.as_slice()),
        (&FIRST_COLUMNS.map(str::to_owned)[..], &["code", "file", "line", "column", "extension"].map(str::to_owned)[..])
    );
    assert_eq!(columns(&windows), ALL_COLUMNS);
    let state = windows.results_window("columns");
    let headings: Vec<&Value> = state.as_array().into_iter().flatten().map(|column| value_at(column, "/heading")).collect();
    assert_eq!(headings, ["Code", "File", "Line", "Col", "Path", "Extension"]);
    let cells: Vec<Value> = results_of(&windows).iter().map(|row| json!([row["path"], row["extension"]])).collect();
    let [app, library] = ["Shop/App", "Shop/Library"].map(|folder| files.path(folder).display().to_string());
    assert_eq!(cells, [json!([app, ".CS"]), json!([library, ""])]);
    let shown = places(&mut main, &ALL_COLUMNS);
    assert!(shown.windows(2).all(|pair| pair[1].0 >= pair[0].0 + pair[0].1 - px(1.0)), "{shown:?}");
    assert!(is_about(shown[4].1, px(200.0)) && is_about(shown[5].1, px(60.0)) && shown[0].1 < code_before - px(200.0), "{shown:?}, Code was {code_before:?}");
    for column in ALL_COLUMNS {
        let (cell, above) = (bounds_of(&mut main, selector(format!("{}-{column}", windows.result_row(0)))), bounds_of(&mut main, heading(column)));
        assert!(cell.left() >= above.left() && cell.right() <= above.right(), "{column}: {cell:?} under {above:?}");
    }
}

/// Covers FINDFILES-074 and FINDFILES-088: each column can be hidden, Code too. The others stay, and the rows still work.
#[test]
fn toggle_column_when_it_is_shown_should_hide_only_that_one() {
    for column in ALL_COLUMNS {
        // Arrange
        let (windows, _files) = with_all_columns().expect("the shell can be set up");
        let mut main = windows.main.clone();
        let others: Vec<&str> = ALL_COLUMNS.into_iter().filter(|other| *other != column).collect();

        // Act
        toggle(&windows, column);

        // Assert
        assert_eq!(columns(&windows), others);
        let drawn: Vec<&str> = ALL_COLUMNS.into_iter().filter(|shown| main.debug_bounds(heading(shown)).is_some()).collect();
        assert_eq!(drawn, others);
        click(&mut main, windows.result_row(1));
        assert_eq!(place(&windows), ("Cart.cs".to_owned(), json!(4)), "without {column}");
        toggle(&windows, column);
        assert_eq!(columns(&windows), ALL_COLUMNS);
    }
}

/// Covers FINDFILES-040 and FINDFILES-088: the last column can be hidden too. The empty row of headings still opens the menu, which brings one back.
#[test]
fn toggle_column_when_it_is_the_last_one_should_leave_a_row_of_headings_with_its_menu() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let place_of_headings = bounds_of(&mut main, heading("file")).center();

    // Act
    for column in FIRST_COLUMNS {
        toggle(&windows, column);
    }
    main.simulate_mouse_down(place_of_headings, MouseButton::Right, Modifiers::none());
    main.simulate_mouse_up(place_of_headings, MouseButton::Right, Modifiers::none());
    main.run_until_parked();

    // Assert
    assert_eq!((columns(&windows), results_of(&windows).len()), (Vec::new(), 3));
    assert!(bounds_of(&mut main, ROWS).top() > place_of_headings.y, "the row of headings is gone");
    assert!(main.debug_bounds(MENUS[0]).is_some(), "the menu does not open");
    press(&mut main, "escape");
    choose_in(&windows, "Show Columns", "Code");
    assert_eq!(columns(&windows), ["code"]);
}

/// Covers FINDFILES-040: the menu of a heading has the rows of the one of a result. Only Copy depends on what is selected.
#[test]
fn right_click_when_on_any_heading_should_open_the_menu_of_the_list() {
    // Arrange
    let (windows, _files) = with_all_columns().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let rows = || -> Vec<Value> { menu_rows(&windows).iter().map(|row| json!([row["kind"], row["label"], row["rows"]])).collect() };
    right_click(&mut main, windows.result_row(0));
    let of_a_result = rows();
    press(&mut main, "escape");

    for column in ALL_COLUMNS {
        // Act
        right_click(&mut main, heading(column));

        // Assert
        assert_eq!((windows.results_window("isContextMenuOpen"), rows()), (json!(true), of_a_result.clone()), "{column}");
        press(&mut main, "escape");
    }
}

/// Covers FINDFILES-074: a line between two headings changes the column at its left alone. Those at its right keep their widths and move along.
#[test]
fn line_when_dragged_should_change_only_the_column_at_its_left() {
    let cases = [("code", -300.0), ("code", 40.0), ("file", -40.0), ("file", 60.0), ("line", 40.0), ("column", 40.0), ("path", -50.0), ("path", 60.0)];
    for (column, distance) in cases {
        // Arrange
        let (windows, _files) = with_all_columns().expect("the shell can be set up");
        let mut main = windows.main.clone();
        let before = places(&mut main, &ALL_COLUMNS);

        // Act
        drag(&windows, column, distance);

        // Assert
        let after = places(&mut main, &ALL_COLUMNS);
        let dragged = ALL_COLUMNS.iter().position(|other| *other == column).expect("the column is one of them");
        for (position, (old, new)) in before.iter().zip(&after).enumerate() {
            let moved = if position > dragged { px(distance) } else { px(0.0) };
            let widened = if position == dragged { px(distance) } else { px(0.0) };
            assert!(is_about(new.0, old.0 + moved) && is_about(new.1, old.1 + widened), "{column} by {distance}: {before:?} became {after:?}");
        }
    }
}

/// Covers FINDFILES-074 and FINDFILES-088: File stops at 100 px and every other column at 35 px, however far the line is dragged.
#[test]
fn line_when_dragged_far_to_the_left_should_stop_at_the_narrowest_width() {
    for (column, narrowest) in [("code", 35.0), ("file", 100.0), ("line", 35.0), ("column", 35.0), ("path", 35.0)] {
        // Arrange
        let (mut windows, _files) = with_all_columns().expect("the shell can be set up");
        drag(&windows, column, 40.0);

        // Act
        drag(&windows, column, -5_000.0);

        // Assert
        let width = bounds_of(&mut windows.main, heading(column)).size.width;
        assert!(is_about(width, px(narrowest)), "{column} is {width:?} wide");
    }
}

/// Covers FINDFILES-074 and FINDFILES-088: when Code is made narrower, room stays free behind the last column, and nothing is there to scroll.
#[test]
fn list_when_its_columns_need_less_room_should_leave_the_rest_free() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let end_before = bounds_of(&mut main, heading("column")).right();

    // Act
    drag(&windows, "code", -300.0);

    // Assert
    let end = bounds_of(&mut main, heading("column")).right();
    assert!(is_about(end_before - end, px(300.0)), "{end_before:?} became {end:?}");
    assert!(main.debug_bounds(SIDE_BAR).is_none(), "there is a scroll bar");
}

/// Covers FINDFILES-088: when the columns do not fit, the list scrolls to the side with a bar, the headings together with the rows.
#[test]
fn list_when_its_columns_do_not_fit_should_scroll_to_the_side() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let last_cell = selector(format!("{}-column", windows.result_row(0)));
    let bar_before = main.debug_bounds(SIDE_BAR).is_some();

    // Act
    drag(&windows, "code", 600.0);
    let (before, view) = (bounds_of(&mut main, heading("column")), bounds_of(&mut main, ROWS));
    let has_bar = main.debug_bounds(SIDE_BAR).is_some();
    scroll(&mut main, point(px(-100_000.0), px(0.0)));

    // Assert
    assert_eq!((bar_before, has_bar), (false, true));
    assert!(before.left() > view.right(), "{before:?} in {view:?}");
    let (above, cell, code) = (bounds_of(&mut main, heading("column")), bounds_of(&mut main, last_cell), bounds_of(&mut main, heading("code")));
    assert!(above.left() > view.left() && above.right() <= view.right() + px(1.0), "{above:?} in {view:?}");
    assert!(cell.left() >= above.left() && cell.right() <= above.right(), "{cell:?} under {above:?}");
    assert!(code.left() < view.left(), "{code:?} in {view:?}");
    scroll(&mut main, point(px(100_000.0), px(0.0)));
    assert_eq!(bounds_of(&mut main, heading("column")), before);
}

/// Covers FINDFILES-074 and ADR 0004: the widths that were dragged and the columns that were chosen are there after a restart.
#[test]
fn columns_when_rustide_is_started_again_should_have_their_widths() {
    // Arrange
    let files = three_lines();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let mut windows = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    toggle(&windows, "path");
    toggle(&windows, "line");
    for (column, distance) in [("code", -200.0), ("file", 45.0), ("column", 30.0)] {
        drag(&windows, column, distance);
    }
    let shown = ["code", "file", "column", "path"];
    let before = places(&mut windows.main, &shown);
    drop(windows);

    // Act
    let mut restarted = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    restarted.shell.find("Total", &[]);

    // Assert
    assert_eq!(columns(&restarted), shown);
    assert_eq!(places(&mut restarted.main, &shown), before);
    assert!(is_about(before[1].1, px(195.0)) && is_about(before[2].1, px(65.0)), "{before:?}");
}
