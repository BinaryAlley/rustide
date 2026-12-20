//! Integration tests for the filters of the columns of the results (FINDFILES-086, FINDFILES-089).
//!
//! What the tests had to settle:
//!
//! - The rows of `columnFilter` are those on the screen, from top to bottom. Each has a `kind`, `clear`, `separator`, `all` or `value`, its `text`, for a value
//!   its number of results as `count`, whether it `isEnabled`, and for a check box whether it `isChecked`, which is null for (Select All) while only some are.
//! - The state `openList` of the results' window is `columnFilter` while the list is open.
//! - The debug selectors of [`icon`] and [`filter_row`].

use gpui::{Bounds, Modifiers, Pixels, Point, ScrollDelta, ScrollEvent, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{NEXT_RESULT, REFRESH, many_files, refusal, value_at},
    results_menu::{TOGGLE_COLUMN, columns, heading},
    results_window::{COPY, place, results_of, selected, toolbar_control},
    window_shell::{CLEAR_ALL_FILTERS, GROUP_BY, ROWS, SEARCH_RESULTS, WindowShell, bounds_of, button, click, press, selector},
};

/// Shows or hides the results whose column `column`, `file`, `path` or `extension`, has the value `value`, or all of them without one, as `isShown` says.
const FILTER_COLUMN: &str = "find-in-files.filter-column";

/// Opens the list of the values of the column `column`.
const SHOW_COLUMN_FILTER: &str = "find-in-files.show-column-filter";

/// Switches List View on and off.
const LIST_VIEW: &str = "find-in-files.list-view";

/// The results of [`filtered_files`], sorted by their text.
const ALL_SHOWN: [&str; 5] = ["Cart.CS:1", "Cart.CS:10", "LICENSE:1", "Zoo.txt:2", "apple.cs:1"];

/// The files of [`filtered_files`] in the order of the alphabet, capitals aside.
const FILES: [&str; 4] = ["Shop/App/apple.cs", "Shop/App/Cart.CS", "Shop/App/Zoo.txt", "Shop/Library/LICENSE"];

/// The columns from left to right in the shell of [`filtered_files`].
const ALL_COLUMNS: [&str; 6] = ["code", "file", "line", "column", "path", "extension"];

/// The columns that have a filter.
const FILTERED_COLUMNS: [&str; 3] = ["file", "path", "extension"];

/// Returns the shell with a solution in which `Total` is in two lines of `Cart.CS` and in one of each other file of [`FILES`], after a search for it
/// without groups and with all columns, so that every result is on the screen, and the solution's files. The word `price` is only in `notes.md`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn filtered_files() -> Result<(WindowShell, SolutionOnDisk), String> {
    let mut files = SolutionOnDisk::new();
    files.write(FILES[0], "Total\n");
    files.write(FILES[1], format!("int count = Total;\n{}Total\n", "\n".repeat(8)));
    files.write(FILES[2], "\n Total\n");
    files.write(FILES[3], "Total\n");
    files.write("Shop/Library/notes.md", "price\n");
    files.add_project("App", &[&FILES[..], &["Shop/Library/notes.md"]].concat());
    let windows = WindowShell::new(Some(&files))?;
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    for column in ["path", "extension"] {
        windows.shell.run(TOGGLE_COLUMN, &[("column", column)]);
    }
    windows.shell.find("Total", &[]);
    Ok((windows, files))
}

/// Returns the debug selector of the icon in the heading of `column` that opens the list.
fn icon(column: &str) -> &'static str {
    selector(format!("{}-filter", heading(column)))
}

/// Returns the debug selector of the row `index` of the list, counted from 0 at its top, the line included.
fn filter_row(index: usize) -> &'static str {
    selector(format!("find-results-filter-row-{index}"))
}

/// Returns the results on the screen, sorted by their text.
fn sorted(windows: &WindowShell) -> Vec<String> {
    let mut shown = windows.shown();
    shown.sort();
    shown
}

/// Returns the rows of the open list.
fn list(windows: &WindowShell) -> Vec<Value> {
    value_at(&windows.results_window("columnFilter"), "/rows").as_array().cloned().unwrap_or_default()
}

/// Returns the values of the open list, each with its number of results and whether it is checked.
fn values(windows: &WindowShell) -> Vec<Value> {
    let rows = list(windows);
    let parts = |row: &Value| ["/text", "/count", "/isChecked"].map(|field| value_at(row, field).clone());
    rows.iter().filter(|row| value_at(row, "/kind") == "value").map(|row| json!(parts(row))).collect()
}

/// Returns whether (Select All) is checked, or null while only some values are.
fn all_checked(windows: &WindowShell) -> Value {
    list(windows).iter().find(|row| value_at(row, "/kind") == "all").map_or_else(|| json!("not there"), |row| value_at(row, "/isChecked").clone())
}

/// Opens the list of `column` by its command.
fn show_list(windows: &WindowShell, column: &str) {
    assert_eq!(windows.shell.run(SHOW_COLUMN_FILTER, &[("column", column)]), CommandOutcome::Completed, "{column}");
    windows.main.run_until_parked();
}

/// Shows or hides the results whose column `column` has the value `value`.
fn set_shown(windows: &WindowShell, (column, value): (&str, &str), is_shown: bool) {
    let outcome = windows.shell.run(FILTER_COLUMN, &[("column", column), ("value", value), ("isShown", &is_shown.to_string())]);
    assert_eq!(outcome, CommandOutcome::Completed, "{column}, {value}");
    windows.main.run_until_parked();
}

/// Moves the pointer to `position` with no button held.
fn point_at(window: &mut VisualTestContext, position: Point<Pixels>) {
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.run_until_parked();
}

/// Moves the pointer to the heading of `column` and clicks its icon.
fn open_list(window: &mut VisualTestContext, column: &str) {
    let position = bounds_of(window, heading(column)).center();
    point_at(window, position);
    click(window, icon(column));
}

/// Returns `texts` as [`sorted`] returns them.
fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

/// Covers FINDFILES-086 and FINDFILES-089: each heading is lighter under the pointer, and those of File, Path and Extension have the icon at their right end
/// then. Away from it there is none, and a click beside the icon opens no list.
#[test]
fn heading_when_the_pointer_is_over_it_should_be_lighter_and_have_its_icon() {
    let icons = |window: &mut VisualTestContext| ALL_COLUMNS.map(|column| window.debug_bounds(icon(column)));
    for hovered in ALL_COLUMNS {
        // Arrange
        let (windows, _files) = filtered_files().expect("the shell can be set up");
        let mut main = windows.main.clone();
        let place = bounds_of(&mut main, heading(hovered));
        let beside = point(place.left() + px(4.0), place.center().y);
        let lightness = |window: &mut VisualTestContext| {
            let (quads, scale) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
            let spot = place.scale(scale).center();
            let mut fills =
                quads.iter().filter(|quad| quad.bounds.intersect(&quad.content_mask.bounds).contains(&spot)).filter_map(|quad| quad.background.as_solid());
            fills.rfind(|fill| fill.a > 0.0).map(|fill| fill.l)
        };
        let rows = bounds_of(&mut main, ROWS).center();
        point_at(&mut main, rows);
        let before = (lightness(&mut main), icons(&mut main));

        // Act
        point_at(&mut main, beside);

        // Assert
        let drawn = icons(&mut main);
        let expected = ALL_COLUMNS.map(|column| column == hovered && FILTERED_COLUMNS.contains(&column));
        assert_eq!((before.1, drawn.map(|bounds| bounds.is_some())), ([None; 6], expected), "{hovered}");
        let is_at_the_end = |bounds: &Bounds<Pixels>| bounds.left() > place.center().x && bounds.right() <= place.right();
        assert!(drawn.iter().flatten().all(is_at_the_end), "{drawn:?} in {place:?}");
        assert!(lightness(&mut main) > before.0, "{hovered} is not lighter than {:?}", before.0);
        main.simulate_click(beside, Modifiers::none());
        main.run_until_parked();
        assert_eq!(windows.results_window("columnFilter"), Value::Null, "{hovered}");
        point_at(&mut main, rows);
        assert_eq!((lightness(&mut main), icons(&mut main)), before, "{hovered}");
    }
}

/// Covers FINDFILES-086: a click on the icon opens the list with Clear Filter, which is disabled, a line, (Select All) and the values with their numbers; for
/// File the values are the whole paths.
#[test]
fn icon_when_clicked_should_open_the_list_of_the_values() {
    // Arrange
    let (windows, files) = filtered_files().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let before = (windows.results_window("columnFilter"), windows.results_window("columnFilters"), windows.results_window("openList"));

    // Act
    open_list(&mut main, "file");

    // Assert
    assert_eq!(before, (Value::Null, json!([]), Value::Null));
    let opened = windows.results_window("columnFilter");
    assert_eq!((&opened["column"], windows.results_window("openList")), (&json!("file"), json!("columnFilter")));
    let rows = list(&windows);
    let first: Vec<Value> = rows.iter().take(3).map(|row| json!([row["kind"], row["text"]])).collect();
    assert_eq!(first, [json!(["clear", "Clear Filter"]), json!(["separator", null]), json!(["all", "(Select All)"])]);
    assert_eq!([&rows[0]["isEnabled"], &rows[2]["isEnabled"], &rows[2]["isChecked"]], [&json!(false), &json!(true), &json!(true)]);
    let expected = [(0, 1), (1, 2), (2, 1), (3, 1)].map(|(file, count)| json!([files.path(FILES[file]).display().to_string(), count, true]));
    assert_eq!(values(&windows), expected);
    let drawn = [0, 1, 2, 3, 4, 5, 6].map(|index| bounds_of(&mut main, filter_row(index)));
    assert!(drawn.windows(2).all(|pair| pair[0].bottom() <= pair[1].top() + px(1.0)), "{drawn:?}");
    assert!(main.debug_bounds(filter_row(7)).is_none());
    assert_eq!(sorted(&windows), ALL_SHOWN);
}

/// Covers FINDFILES-086 and FINDFILES-089: the values are in the order of the alphabet, capitals aside, with an empty one first, and each is there once. Those
/// of Path are folders, and extensions that differ only in capitals are one value.
#[test]
fn show_column_filter_when_run_should_list_the_values_in_their_order() {
    // Arrange
    let (windows, files) = filtered_files().expect("the shell can be set up");
    let lower = |name: &str| files.path(name).display().to_string().to_lowercase();
    let cases = [
        ("file", json!([[lower(FILES[0]), 1], [lower(FILES[1]), 2], [lower(FILES[2]), 1], [lower(FILES[3]), 1]])),
        ("path", json!([[lower("Shop/App"), 4], [lower("Shop/Library"), 1]])),
        ("extension", json!([["<blank>", 1], [".cs", 3], [".txt", 1]])),
    ];
    for (column, expected) in cases {
        // Act
        show_list(&windows, column);

        // Assert
        let listed: Vec<Value> = values(&windows).iter().map(|value| json!([value[0].as_str().unwrap_or_default().to_lowercase(), value[1]])).collect();
        assert_eq!((&windows.results_window("columnFilter")["column"], json!(listed)), (&json!(column), expected), "{column}");
        press(&mut windows.main.clone(), "escape");
    }
}

/// Covers FINDFILES-086 and FINDFILES-089: a click on a value hides its results and another one shows them again. The list stays open meanwhile, its numbers
/// stay, and the icon is there while something is hidden, wherever the pointer is.
#[test]
fn value_when_clicked_should_hide_its_results_until_the_next_click() {
    // Arrange
    let (windows, _files) = filtered_files().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let (results, summary) = (windows.shell.results(), windows.results_window("summary"));
    open_list(&mut main, "file");
    let numbers = || values(&windows).iter().map(|value| value[1].clone()).collect::<Vec<_>>();
    let before = numbers();

    // Act
    click(&mut main, filter_row(4));

    // Assert
    assert_eq!(sorted(&windows), ["LICENSE:1", "Zoo.txt:2", "apple.cs:1"]);
    let checked: Vec<Value> = values(&windows).iter().map(|value| value[2].clone()).collect();
    assert_eq!((checked, all_checked(&windows)), ([true, false, true, true].map(Value::from).to_vec(), Value::Null));
    assert_eq!((numbers(), windows.results_window("columnFilters")), (before, json!(["file"])));
    assert_eq!(list(&windows)[0]["isEnabled"], true);
    assert_eq!((windows.shell.results(), windows.results_window("summary")), (results, summary));
    let rows = bounds_of(&mut main, ROWS).center();
    point_at(&mut main, rows);
    assert_eq!(FILTERED_COLUMNS.map(|column| main.debug_bounds(icon(column)).is_some()), [true, false, false]);
    click(&mut main, filter_row(4));
    assert_eq!((sorted(&windows), all_checked(&windows)), (owned(&ALL_SHOWN), json!(true)));
    assert_eq!(windows.results_window("columnFilters"), json!([]));
}

/// Covers FINDFILES-089: (Select All) unchecks all values while some or all are checked, and checks all while none is.
#[test]
fn select_all_when_clicked_should_check_all_only_while_none_is() {
    // Arrange
    let (windows, _files) = filtered_files().expect("the shell can be set up");
    let mut main = windows.main.clone();
    open_list(&mut main, "file");
    let mut click_row = |index: usize| {
        click(&mut main, filter_row(index));
        (windows.shown().len(), all_checked(&windows))
    };

    // Act
    let steps = [2, 2, 3, 2].map(&mut click_row);

    // Assert
    assert_eq!(steps, [(0, json!(false)), (5, json!(true)), (4, Value::Null), (0, json!(false))]);
}

/// Covers FINDFILES-086 and FINDFILES-089: Clear Filter takes back the filter of its column only, and closes the list. Down then goes into the list of
/// results.
#[test]
fn clear_filter_when_clicked_should_show_all_values_of_the_column_and_close() {
    // Arrange
    let (windows, files) = filtered_files().expect("the shell can be set up");
    let mut main = windows.main.clone();
    set_shown(&windows, ("extension", ".txt"), false);
    set_shown(&windows, ("file", &files.path(FILES[0]).display().to_string()), false);
    let before = sorted(&windows);
    open_list(&mut main, "extension");

    // Act
    click(&mut main, filter_row(0));

    // Assert
    assert_eq!((before, sorted(&windows)), (owned(&ALL_SHOWN[..3]), owned(&ALL_SHOWN[..4])));
    assert_eq!((windows.results_window("columnFilter"), windows.results_window("columnFilters")), (Value::Null, json!(["file"])));
    assert!(main.debug_bounds(filter_row(0)).is_none(), "the list is still drawn");
    press(&mut main, "down");
    assert_eq!(selected(&windows), [0]);
}

/// Covers FINDFILES-089: the list closes with Esc and with a click elsewhere, and what was chosen stays. Clear Filter does nothing while it is disabled.
#[test]
fn list_when_left_should_close_and_keep_the_filter() {
    for closes_by_key in [true, false] {
        // Arrange
        let (windows, _files) = filtered_files().expect("the shell can be set up");
        let mut main = windows.main.clone();
        open_list(&mut main, "file");
        click(&mut main, filter_row(0));
        let is_open = windows.results_window("columnFilter") != Value::Null;
        click(&mut main, filter_row(3));

        // Act
        if closes_by_key {
            press(&mut main, "escape");
        } else {
            let corner = bounds_of(&mut main, ROWS).bottom_left() + point(px(30.0), px(-5.0));
            main.simulate_click(corner, Modifiers::none());
            main.run_until_parked();
        }

        // Assert
        assert!(is_open, "Clear Filter closed the list while it was disabled");
        assert_eq!((windows.results_window("columnFilter"), windows.results_window("openList")), (Value::Null, Value::Null), "by key: {closes_by_key}");
        assert_eq!(sorted(&windows), ALL_SHOWN[..4]);
    }
}

/// Covers FINDFILES-089: after Esc, Down goes from the heading into the list: to the first result that is shown, or on from the one that was selected.
#[test]
fn down_when_the_list_was_closed_with_escape_should_go_into_the_results() {
    for (selected_before, expected) in [(None, 0), (Some(1), 2)] {
        // Arrange
        let (windows, _files) = filtered_files().expect("the shell can be set up");
        let mut main = windows.main.clone();
        if let Some(position) = selected_before {
            click(&mut main, windows.result_row(position));
        }
        open_list(&mut main, "file");
        press(&mut main, "escape");

        // Act
        press(&mut main, "down");

        // Assert
        assert_eq!((windows.results_window("columnFilter"), selected(&windows)), (Value::Null, vec![expected]), "{selected_before:?}");
    }
}

/// Covers FINDFILES-089: the command hides and shows one value, whatever its capitals for Extension, or all of them without one. An empty extension is "".
#[test]
fn filter_column_when_run_should_hide_and_show_what_it_names() {
    // Arrange
    let (windows, files) = filtered_files().expect("the shell can be set up");
    let [cart, library] = [FILES[1], "Shop/Library"].map(|name| files.path(name).display().to_string());
    let cases = [("file", cart.as_str(), 3), ("path", &library, 4), ("extension", ".cs", 2), ("extension", ".CS", 2), ("extension", "", 4)];
    for (column, value, count) in cases {
        // Act
        set_shown(&windows, (column, value), false);
        let hidden = (windows.shown().len(), windows.results_window("columnFilters"));
        set_shown(&windows, (column, value), true);
        let shown_again = windows.shown().len();
        let without_any = windows.shell.run(FILTER_COLUMN, &[("column", column), ("isShown", "false")]);
        let left = windows.shown().len();
        let with_all = windows.shell.run(FILTER_COLUMN, &[("column", column), ("isShown", "true")]);

        // Assert
        assert_eq!((hidden, shown_again), ((count, json!([column])), 5), "{column}, {value:?}");
        assert_eq!((without_any, left, with_all), (CommandOutcome::Completed, 0, CommandOutcome::Completed), "{column}");
        assert_eq!((windows.shown().len(), windows.results_window("columnFilters")), (5, json!([])), "{column}");
    }
}

/// Covers FINDFILES-089: a column that does not exist or has no filter, a value that no result has, and an `isShown` that is missing or makes no sense are
/// refused with the reason. So is the list of a column that is hidden.
#[test]
fn filter_column_when_an_argument_makes_no_sense_should_refuse_and_change_nothing() {
    // Arrange
    let (windows, _files) = filtered_files().expect("the shell can be set up");
    set_shown(&windows, ("extension", ".cs"), false);
    windows.shell.run(TOGGLE_COLUMN, &[("column", "path")]);
    let cases = [
        (FILTER_COLUMN, &[("column", "project"), ("isShown", "false")][..]),
        (FILTER_COLUMN, &[("column", "code"), ("value", "Total"), ("isShown", "false")]),
        (FILTER_COLUMN, &[("column", "line"), ("value", "1"), ("isShown", "false")]),
        (FILTER_COLUMN, &[("column", "column"), ("isShown", "false")]),
        (FILTER_COLUMN, &[("isShown", "false")]),
        (FILTER_COLUMN, &[("column", "extension"), ("value", ".txt")]),
        (FILTER_COLUMN, &[("column", "extension"), ("value", ".txt"), ("isShown", "perhaps")]),
        (FILTER_COLUMN, &[("column", "extension"), ("value", ".rs"), ("isShown", "false")]),
        (SHOW_COLUMN_FILTER, &[("column", "project")]),
        (SHOW_COLUMN_FILTER, &[("column", "code")]),
        (SHOW_COLUMN_FILTER, &[("column", "line")]),
        (SHOW_COLUMN_FILTER, &[("column", "column")]),
        (SHOW_COLUMN_FILTER, &[("column", "path")]),
        (SHOW_COLUMN_FILTER, &[]),
    ];

    for (command, arguments) in cases {
        // Act
        let outcome = windows.shell.run(command, arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{command}, {arguments:?}: {outcome:?}");
        assert_eq!((sorted(&windows), windows.results_window("columnFilters")), (owned(&ALL_SHOWN[2..4]), json!(["extension"])), "{command}, {arguments:?}");
        assert_eq!(windows.results_window("columnFilter"), Value::Null, "{command}, {arguments:?}");
    }
}

/// Covers FINDFILES-072, FINDFILES-086 and FINDFILES-089: only results that fit all filters are shown, and the values and numbers of a list are those of all
/// results, also while another column or the search box hides some.
#[test]
fn values_when_other_filters_are_on_should_be_those_of_all_results() {
    // Arrange
    let (windows, files) = filtered_files().expect("the shell can be set up");
    windows.shell.run(SEARCH_RESULTS, &[("text", ".cs")]);
    set_shown(&windows, ("file", &files.path(FILES[1]).display().to_string()), false);

    // Act
    show_list(&windows, "extension");

    // Assert
    assert_eq!(windows.shown(), ["apple.cs:1"]);
    let numbers: Vec<Value> = values(&windows).iter().map(|value| json!([value[1], value[2]])).collect();
    assert_eq!(numbers, [json!([1, true]), json!([3, true]), json!([1, true])]);
}

/// Covers FINDFILES-073 and FINDFILES-089: a value that comes later is shown and checked, since only unchecked ones are hidden, also when all were unchecked.
#[test]
fn values_when_results_are_added_later_should_be_shown() {
    for unchecks_all in [false, true] {
        // Arrange
        let (windows, _files) = filtered_files().expect("the shell can be set up");
        if unchecks_all {
            windows.shell.run(FILTER_COLUMN, &[("column", "extension"), ("isShown", "false")]);
        } else {
            set_shown(&windows, ("extension", ".cs"), false);
        }
        let before = windows.shown().len();

        // Act
        windows.shell.find("price", &[("appendResults", "true")]);

        // Assert
        assert_eq!((before, windows.shown().len()), if unchecks_all { (0, 1) } else { (2, 3) });
        show_list(&windows, "extension");
        let checked: Vec<Value> = values(&windows).iter().map(|value| json!([value[1], value[2]])).collect();
        let is_kept = !unchecks_all;
        let expected = [json!([1, is_kept]), json!([3, false]), json!([1, true]), json!([1, is_kept])];
        assert_eq!((checked, all_checked(&windows)), (expected.to_vec(), Value::Null));
    }
}

/// Covers FINDFILES-089: the filter of a column stays when the column is hidden, and when it is shown again.
#[test]
fn filter_when_its_column_is_hidden_should_stay() {
    // Arrange
    let (windows, _files) = filtered_files().expect("the shell can be set up");
    set_shown(&windows, ("extension", ".cs"), false);
    let before = sorted(&windows);

    // Act
    windows.shell.run(TOGGLE_COLUMN, &[("column", "extension")]);

    // Assert
    assert_eq!(columns(&windows), ALL_COLUMNS[..5]);
    assert_eq!((results_of(&windows).len(), windows.results_window("columnFilters")), (2, json!(["extension"])));
    windows.shell.run(TOGGLE_COLUMN, &[("column", "extension")]);
    assert_eq!((before, sorted(&windows)), (owned(&ALL_SHOWN[2..4]), owned(&ALL_SHOWN[2..4])));
}

/// Covers FINDFILES-072 and FINDFILES-089: Clear All Filters is enabled by a filter of a column and takes back those of all columns.
#[test]
fn clear_all_filters_when_columns_are_filtered_should_take_them_back_too() {
    // Arrange
    let (windows, files) = filtered_files().expect("the shell can be set up");
    let is_enabled = || toolbar_control(&windows, CLEAR_ALL_FILTERS)["isEnabled"].clone();
    let at_first = is_enabled();
    set_shown(&windows, ("extension", ".cs"), false);
    set_shown(&windows, ("path", &files.path("Shop/Library").display().to_string()), false);
    let while_filtered = (is_enabled(), windows.shown());

    // Act
    click(&mut windows.main.clone(), button(CLEAR_ALL_FILTERS));

    // Assert
    assert_eq!((at_first, while_filtered), (json!(false), (json!(true), owned(&["Zoo.txt:2"]))));
    assert_eq!((is_enabled(), sorted(&windows)), (json!(false), owned(&ALL_SHOWN)));
    assert_eq!(windows.results_window("columnFilters"), json!([]));
}

/// Covers FINDFILES-072 and FINDFILES-086: Refresh keeps the filters of the columns, and a new search begins without them.
#[test]
fn find_all_when_columns_were_filtered_should_begin_without_filters_unlike_refresh() {
    // Arrange
    let (windows, _files) = filtered_files().expect("the shell can be set up");
    set_shown(&windows, ("extension", ".cs"), false);

    // Act
    windows.shell.run(REFRESH, &[]);
    let after_refresh = (sorted(&windows), windows.results_window("columnFilters"));
    windows.shell.find("Total", &[]);

    // Assert
    assert_eq!(after_refresh, (owned(&ALL_SHOWN[2..4]), json!(["extension"])));
    assert_eq!((sorted(&windows), windows.results_window("columnFilters")), (owned(&ALL_SHOWN), json!([])));
}

/// Covers FINDFILES-035, FINDFILES-036, FINDFILES-072 and FINDFILES-086: F8, Copy, the numbers of the groups and List View go by what the filters of the
/// columns show.
#[test]
fn filter_column_when_results_are_hidden_should_hide_them_everywhere() {
    // Arrange
    let (windows, _files) = filtered_files().expect("the shell can be set up");
    let mut main = windows.main.clone();

    // Act
    set_shown(&windows, ("extension", ".cs"), false);

    // Assert
    let mut visited = [(); 2].map(|()| {
        windows.shell.run(NEXT_RESULT, &[]);
        let (file, line) = place(&windows);
        format!("{file}:{line}")
    });
    visited.sort();
    assert_eq!(visited, ["LICENSE:1", "Zoo.txt:2"]);
    click(&mut main, windows.result_row(0));
    press(&mut main, "shift-end");
    windows.shell.run(COPY, &[]);
    let copied = windows.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    assert!(copied.lines().count() == 2 && !copied.to_lowercase().contains(".cs("), "{copied}");
    windows.shell.run(LIST_VIEW, &[]);
    assert_eq!(results_of(&windows).len(), 2);
    windows.shell.run(LIST_VIEW, &[]);
    windows.shell.run(GROUP_BY, &[("grouping", "path")]);
    let rows = windows.rows();
    let count: u64 = rows.iter().filter(|row| row["kind"] == "group").filter_map(|row| row["count"].as_u64()).max().unwrap_or_default();
    assert_eq!(count, 2, "{rows:?}");
}

/// Covers FINDFILES-041 and FINDFILES-086: a list with very many values makes only the rows on the screen, and scrolls to the last one.
#[test]
fn list_when_there_are_very_many_values_should_scroll_through_them() {
    // Arrange
    let files = many_files(500);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.find("Price", &[]);
    open_list(&mut main, "file");
    let before = values(&windows);

    // Act
    let position = bounds_of(&mut main, filter_row(4)).center();
    let delta = ScrollDelta::Pixels(point(px(0.0), px(-1_000_000.0)));
    main.simulate_event(ScrollEvent { position, delta, modifiers: Modifiers::none(), ..ScrollEvent::default() });
    main.run_until_parked();

    // Assert
    assert!(!before.is_empty() && before.len() < 200, "{} values on the screen", before.len());
    let last = values(&windows).last().cloned().unwrap_or_default();
    assert!(last[0].as_str().is_some_and(|path| path.ends_with("File499.txt")), "{last}");
}
