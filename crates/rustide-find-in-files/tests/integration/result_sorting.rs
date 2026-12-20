//! Integration tests for sorting the results by a column (FINDFILES-090). What every list with columns does for it is tested in rustide-user-interface.
//!
//! What the tests had to settle: the triangle in the heading of the sorted column has the debug selectors of [`triangle`].

use gpui::{Modifiers, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{NEXT_RESULT, PREVIOUS_RESULT, REFRESH, many_files, refusal, value_at},
    results_menu::{TOGGLE_COLUMN, heading},
    results_window::{COPY, place, selected},
    window_shell::{GROUP_BY, KEEP_RESULTS, SEARCH_RESULTS, WindowShell, bounds_of, click, press, selector},
};

/// Sorts by the column `column` in the `direction` `up` or `down`, or not at all with `none`.
const SORT_RESULTS: &str = "find-in-files.sort-results";

/// Switches List View on and off.
const LIST_VIEW: &str = "find-in-files.list-view";

/// The columns that are there at first.
const FIRST_COLUMNS: [&str; 4] = ["code", "file", "line", "column"];

/// The results of [`unsorted`] in the order of the search. Their code is `beta Total`, `Total`, `Alpha Total`, `alpha Total` and `Total`, and their columns
/// are 6, 1, 7, 11 and 1.
const FOUND: [&str; 5] = ["Cart.cs:1", "Cart.cs:2", "Cart.cs:10", "zoo.txt:2", "apple.CS:3"];

/// Returns the shell after a search for `Total` without groups, so that every result is on the screen, and the solution's files. `gamma` is only in line 5 of
/// `Cart.cs`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn unsorted() -> Result<(WindowShell, SolutionOnDisk), String> {
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "Shop/App/zoo.txt", "Shop/Library/apple.CS"];
    files.write(names[0], "beta Total\nTotal\n\n\ngamma\n\n\n\n\nAlpha Total\n");
    files.write(names[1], "\n    alpha Total\n");
    files.write(names[2], "\n\nTotal\n");
    files.add_project("App", &names);
    let windows = WindowShell::new(Some(&files))?;
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.shell.find("Total", &[]);
    Ok((windows, files))
}

/// Sorts by `column` in `direction` and waits until it is done.
fn sort(windows: &WindowShell, column: &str, direction: &str) {
    let outcome = windows.shell.run(SORT_RESULTS, &[("column", column), ("direction", direction)]);
    windows.shell.settle();
    assert_eq!(outcome, CommandOutcome::Completed, "{column}, {direction}");
}

/// Returns the state of the sorting by `column` in `direction`.
fn sorting(column: &str, direction: &str) -> Value {
    json!({ "column": column, "direction": direction })
}

/// Returns the results of [`FOUND`] at `positions`.
fn found<const COUNT: usize>(positions: [usize; COUNT]) -> Vec<&'static str> {
    positions.into_iter().filter_map(|position| FOUND.get(position).copied()).collect()
}

/// Returns the debug selector of the triangle in the heading of `column` that points `direction`, `up` or `down`.
fn triangle(column: &str, direction: &str) -> &'static str {
    selector(format!("{}-sorted-{direction}", heading(column)))
}

/// Returns the triangles that are drawn, each with its column and its direction.
fn triangles(window: &mut VisualTestContext) -> Vec<(&'static str, &'static str)> {
    let all = FIRST_COLUMNS.into_iter().flat_map(|column| ["up", "down"].map(|direction| (column, direction)));
    all.filter(|(column, direction)| window.debug_bounds(triangle(column, direction)).is_some()).collect()
}

/// Clicks the heading of `column` at its left, away from the icon of its filter, and waits until the rows are sorted.
fn click_heading(windows: &WindowShell, column: &str) {
    let mut main = windows.main.clone();
    let place = bounds_of(&mut main, heading(column));
    main.simulate_click(point(place.left() + px(5.0), place.center().y), Modifiers::none());
    windows.shell.settle();
}

/// Covers FINDFILES-090: each column sorts upwards and downwards, texts without regard to capitals, Line and Col by number, and equal rows keep their order
/// in both directions. A column that is not shown sorts too. With `none` the order of the search is back.
#[test]
fn sort_results_when_run_should_order_the_rows_by_that_column() {
    let cases = [
        ("code", [2, 3, 0, 1, 4], [1, 4, 0, 2, 3]),
        ("file", [4, 0, 1, 2, 3], [3, 0, 1, 2, 4]),
        ("line", [0, 1, 3, 4, 2], [2, 4, 1, 3, 0]),
        ("column", [1, 4, 0, 2, 3], [3, 2, 0, 1, 4]),
        ("path", [0, 1, 2, 3, 4], [4, 0, 1, 2, 3]),
        ("extension", [0, 1, 2, 4, 3], [3, 0, 1, 2, 4]),
    ];
    let (windows, _files) = unsorted().expect("the shell can be set up");
    let (results, summary) = (windows.shell.results(), windows.results_window("summary"));
    assert_eq!((windows.shown().as_slice(), windows.results_window("sorting")), (&FOUND.map(str::to_owned)[..], Value::Null));
    for (column, upwards, downwards) in cases {
        for (direction, expected) in [("up", upwards), ("down", downwards)] {
            // Act
            sort(&windows, column, direction);

            // Assert
            assert_eq!(
                (windows.shown(), windows.results_window("sorting")),
                (found(expected).into_iter().map(str::to_owned).collect(), sorting(column, direction))
            );
        }
        assert_eq!((windows.shell.results(), windows.results_window("summary")), (results.clone(), summary.clone()), "{column}");
        sort(&windows, column, "none");
        assert_eq!((windows.shown().as_slice(), windows.results_window("sorting")), (&FOUND.map(str::to_owned)[..], Value::Null), "{column}");
    }
}

/// Covers FINDFILES-090: clicks on a heading sort upwards, downwards and not at all, and the first one on another heading upwards. A triangle behind the name
/// shows the direction, and there is only one.
#[test]
fn heading_when_clicked_should_sort_upwards_then_downwards_then_not_at_all() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let steps = [
        ("line", Some("up"), [0, 1, 3, 4, 2]),
        ("line", Some("down"), [2, 4, 1, 3, 0]),
        ("line", None, [0, 1, 2, 3, 4]),
        ("line", Some("up"), [0, 1, 3, 4, 2]),
        ("file", Some("up"), [4, 0, 1, 2, 3]),
        ("column", Some("up"), [1, 4, 0, 2, 3]),
        ("code", Some("up"), [2, 3, 0, 1, 4]),
        ("code", Some("down"), [1, 4, 0, 2, 3]),
    ];
    assert_eq!(triangles(&mut main), Vec::new());

    for (step, (column, direction, expected)) in steps.into_iter().enumerate() {
        // Act
        click_heading(&windows, column);

        // Assert
        assert_eq!(windows.results_window("sorting"), direction.map_or(Value::Null, |direction| sorting(column, direction)), "step {step}");
        assert_eq!(windows.shown(), found(expected), "step {step}");
        assert_eq!(triangles(&mut main), direction.map(|direction| (column, direction)).into_iter().collect::<Vec<_>>(), "step {step}");
        if let Some(direction) = direction {
            let (drawn, around) = (bounds_of(&mut main, triangle(column, direction)), bounds_of(&mut main, heading(column)));
            assert!(drawn.left() > around.left() && drawn.left() < around.right(), "step {step}: {drawn:?} in {around:?}");
        }
    }
}

/// Covers FINDFILES-090: with groups only the rows inside of each group are sorted, and the rows of the groups keep their places.
#[test]
fn sort_results_when_there_are_groups_should_sort_only_inside_of_them() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    windows.shell.run(GROUP_BY, &[("grouping", "path")]);
    let outline = || -> Vec<Value> {
        let name = |row: &Value| if row["kind"] == "group" { row["text"].clone() } else { json!(format!("{}:{}", row["file"], row["line"]).replace('"', "")) };
        windows.rows().iter().map(name).collect()
    };
    let before = outline();

    // Act
    sort(&windows, "line", "down");

    // Assert
    let is_result = |name: &Value| FOUND.iter().any(|result| name == result);
    let groups = |rows: &[Value]| -> Vec<(usize, Value)> { rows.iter().cloned().enumerate().filter(|(_, name)| !is_result(name)).collect() };
    assert!(groups(&before).len() >= 2, "{before:?}");
    assert_eq!(groups(&outline()), groups(&before));
    assert_eq!(windows.shown(), found([2, 1, 3, 0, 4]));
}

/// Covers FINDFILES-072 and FINDFILES-090: what the filters leave is sorted, and what they hide comes back to its place.
#[test]
fn sort_results_when_results_are_hidden_should_order_those_that_are_shown() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    windows.shell.run(SEARCH_RESULTS, &[("text", "a Total")]);

    // Act
    sort(&windows, "line", "down");

    // Assert
    assert_eq!(windows.shown(), found([2, 3, 0]));
    windows.shell.run(SEARCH_RESULTS, &[("text", "")]);
    windows.shell.settle();
    assert_eq!(windows.shown(), found([2, 4, 1, 3, 0]));
}

/// Covers FINDFILES-034, FINDFILES-035 and FINDFILES-090: F8, Shift+F8, the arrow keys and Copy go by the order that is shown.
#[test]
fn next_result_when_the_results_are_sorted_should_go_by_their_order() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    let mut main = windows.main.clone();
    sort(&windows, "line", "up");
    let at_caret = || {
        let (file, line) = place(&windows);
        format!("{file}:{line}")
    };

    // Act
    let visited = [NEXT_RESULT, NEXT_RESULT, NEXT_RESULT, NEXT_RESULT, NEXT_RESULT, NEXT_RESULT, PREVIOUS_RESULT, PREVIOUS_RESULT].map(|command| {
        windows.shell.run(command, &[]);
        at_caret()
    });

    // Assert
    assert_eq!(visited.as_slice(), found([0, 1, 3, 4, 2, 0, 2, 4]));
    click(&mut main, windows.result_row(0));
    press(&mut main, "down down");
    assert_eq!(at_caret(), FOUND[3]);
    press(&mut main, "home shift-end");
    windows.shell.run(COPY, &[]);
    let copied = windows.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    let lines: Vec<&str> = copied.lines().filter_map(|line| line.rsplit_once("):")?.0.rsplit_once('(')).map(|(_, line)| line).collect();
    assert_eq!(lines, ["1", "2", "2", "3", "10"], "{copied}");
}

/// Covers FINDFILES-090: the selected result stays selected when its row goes to another place, and nothing is opened.
#[test]
fn sort_results_when_a_result_is_selected_should_keep_it_selected() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    click(&mut windows.main.clone(), windows.result_row(2));
    let before = (selected(&windows), place(&windows));

    // Act
    let after = ["up", "down", "none"].map(|direction| {
        sort(&windows, "line", direction);
        selected(&windows)
    });

    // Assert
    assert_eq!((before.0, after), (vec![2], [vec![4], vec![0], vec![2]]));
    assert_eq!(place(&windows), before.1);
}

/// Covers FINDFILES-090: the sorting stays for the next search in the same window and for Refresh, and appended results go to their places.
#[test]
fn find_all_when_the_results_were_sorted_should_sort_the_new_ones_too() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    sort(&windows, "line", "down");

    // Act
    let after_each = [("a Total", false), ("Total", false), ("gamma", true)].map(|(text, appends)| {
        windows.shell.find(text, &[("appendResults", &appends.to_string())]);
        windows.shell.settle();
        windows.shown()
    });
    windows.shell.run(REFRESH, &[]);
    windows.shell.settle();

    // Assert
    let with_both = ["Cart.cs:10", "Cart.cs:5", "apple.CS:3", "Cart.cs:2", "zoo.txt:2", "Cart.cs:1"];
    assert_eq!(after_each, [found([2, 3, 0]), found([2, 4, 1, 3, 0]), with_both.to_vec()]);
    assert_eq!((windows.shown(), windows.results_window("sorting")), (with_both.map(str::to_owned).to_vec(), sorting("line", "down")));
}

/// Covers FINDFILES-073 and FINDFILES-090: a new results window begins without sorting, and the one that was kept has its own.
#[test]
fn find_all_when_the_sorted_results_are_kept_should_begin_unsorted_in_the_new_window() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    sort(&windows, "line", "down");
    windows.shell.run(KEEP_RESULTS, &[]);

    // Act
    windows.shell.find("Total", &[]);

    // Assert
    let in_the_new_one = (windows.shown(), windows.results_window("sorting"));
    windows.show_results(1);
    windows.shell.settle();
    let in_the_kept_one = (windows.shown(), windows.results_window("sorting"));
    assert_eq!(in_the_new_one, (FOUND.map(str::to_owned).to_vec(), Value::Null));
    assert_eq!(in_the_kept_one, (found([2, 4, 1, 3, 0]).into_iter().map(str::to_owned).collect(), sorting("line", "down")));
}

/// Covers FINDFILES-090: nothing is sorted after a restart.
#[test]
fn results_when_rustide_is_started_again_should_be_in_the_order_of_the_search() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be made");
    let (_, files) = unsorted().expect("the shell can be set up");
    let first = WindowShell::with_settings(Some(&files), Some(settings.path())).expect("the shell can be set up");
    first.shell.run(GROUP_BY, &[("grouping", "none")]);
    first.shell.find("Total", &[]);
    sort(&first, "line", "down");
    drop(first);

    // Act
    let restarted = WindowShell::with_settings(Some(&files), Some(settings.path())).expect("the shell can be set up");
    restarted.shell.find("Total", &[]);

    // Assert
    assert_eq!((restarted.shown().as_slice(), restarted.results_window("sorting")), (&FOUND.map(str::to_owned)[..], Value::Null));
}

/// Covers FINDFILES-090: List View keeps the order of the search, also for F8. A sorting that was chosen before or meanwhile shows once the table is back.
#[test]
fn list_view_when_the_results_are_sorted_should_keep_the_order_of_the_search() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    sort(&windows, "line", "down");

    // Act
    windows.shell.run(LIST_VIEW, &[]);
    windows.shell.settle();

    // Assert
    let has_search_order = || -> Vec<bool> {
        let rows = windows.rows();
        let results = rows.iter().filter(|row| row["kind"] == "result");
        results.zip(FOUND).map(|(row, result)| row["text"].as_str().is_some_and(|text| text.contains(&format!("{}):", result.replace(':', "("))))).collect()
    };
    assert_eq!(has_search_order(), [true; 5], "{:?}", windows.rows());
    windows.shell.run(NEXT_RESULT, &[]);
    windows.shell.run(NEXT_RESULT, &[]);
    assert_eq!(place(&windows), ("Cart.cs".to_owned(), json!(2)));
    sort(&windows, "file", "up");
    assert_eq!((has_search_order(), windows.results_window("sorting")), (vec![true; 5], sorting("file", "up")));
    windows.shell.run(LIST_VIEW, &[]);
    windows.shell.settle();
    assert_eq!(windows.shown(), found([4, 0, 1, 2, 3]));
}

/// Covers FINDFILES-090: the sorting of a column goes on when the column is hidden, and its triangle is there again with the column.
#[test]
fn sort_results_when_the_column_is_hidden_should_go_on() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    let mut main = windows.main.clone();
    sort(&windows, "line", "up");

    // Act
    windows.shell.run(TOGGLE_COLUMN, &[("column", "line")]);
    windows.shell.settle();

    // Assert
    assert_eq!(windows.results_window("sorting"), sorting("line", "up"));
    let files: Vec<Value> = windows.rows().iter().map(|row| value_at(row, "/file").clone()).collect();
    assert_eq!(files, ["Cart.cs", "Cart.cs", "zoo.txt", "apple.CS", "Cart.cs"]);
    assert_eq!(triangles(&mut main), Vec::new());
    windows.shell.run(TOGGLE_COLUMN, &[("column", "line")]);
    assert_eq!(triangles(&mut main), [("line", "up")]);
}

/// Covers FINDFILES-090: the results of a search that runs go to their places.
#[test]
fn rows_when_a_sorted_search_has_ended_should_all_be_in_their_places() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.shell.find("Price", &[]);
    sort(&windows, "file", "down");
    windows.shell.start_finding("Total", &[]);
    let status = value_at(&windows.shell.run_until_something_is_found(), "/search/status").clone();

    // Act
    windows.shell.settle();

    // Assert
    assert_eq!(status, "running");
    let expected = ["File199.txt:1", "File199.txt:3", "File198.txt:1", "File198.txt:3", "File197.txt:1"];
    assert_eq!(windows.shown().get(..5), Some(&expected.map(str::to_owned)[..]));
}

/// Covers FINDFILES-041 and FINDFILES-090: as many results as are kept can be sorted, and a click on the first row goes to that result.
#[test]
fn sort_results_when_there_are_very_many_results_should_sort_all_of_them() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let lines: Vec<String> = (1..=100_000).map(|number| format!("Total {number}\n")).collect();
    files.write("Shop/App/Long.txt", lines.concat());
    files.add_project("App", &["Shop/App/Long.txt"]);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.shell.find("Total", &[]);

    // Act
    sort(&windows, "line", "down");

    // Assert
    assert_eq!(windows.shown().get(..2), Some(&["Long.txt:100000".to_owned(), "Long.txt:99999".to_owned()][..]));
    click(&mut windows.main.clone(), windows.result_row(1));
    assert_eq!(place(&windows), ("Long.txt".to_owned(), json!(99_999)));
}

/// Covers FINDFILES-090: an unknown column or direction is refused with the reason, and so is a direction without a column. Only `none` needs no column.
#[test]
fn sort_results_when_an_argument_makes_no_sense_should_refuse_and_change_nothing() {
    // Arrange
    let (windows, _files) = unsorted().expect("the shell can be set up");
    sort(&windows, "line", "up");
    let cases = [
        &[("column", "project"), ("direction", "up")][..],
        &[("column", ""), ("direction", "up")],
        &[("column", "file"), ("direction", "sideways")],
        &[("column", "file")],
        &[("direction", "up")],
        &[("direction", "down")],
        &[],
    ];

    for arguments in cases {
        // Act
        let outcome = windows.shell.run(SORT_RESULTS, arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{arguments:?}: {outcome:?}");
        assert_eq!(
            (windows.shown(), windows.results_window("sorting")),
            (found([0, 1, 3, 4, 2]).into_iter().map(str::to_owned).collect(), sorting("line", "up"))
        );
    }
    let outcome = windows.shell.run(SORT_RESULTS, &[("direction", "none")]);
    windows.shell.settle();
    assert_eq!((outcome, windows.results_window("sorting")), (CommandOutcome::Completed, Value::Null));
    assert_eq!(windows.shown(), FOUND);
}
