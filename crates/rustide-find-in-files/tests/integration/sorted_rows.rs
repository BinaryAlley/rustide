//! Integration tests for sorted results while something else changes them (FINDFILES-090): a filter, an edit, and a search that runs.

use std::time::Duration;

use gpui::{Modifiers, point, px};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::{
    find_shell::{many_files, value_at},
    results_menu::heading,
    results_window::searched,
    window_shell::{GROUP_BY, WindowShell, bounds_of, click, selector},
};

/// Sorts the results by a column.
const SORT_RESULTS: &str = "find-in-files.sort-results";

/// Covers FINDFILES-089 and FINDFILES-090: a click on the icon of the filter opens the list and does not sort.
#[test]
fn filter_icon_when_clicked_should_not_sort() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let around = bounds_of(&mut main, heading("file"));
    main.simulate_mouse_move(point(around.left() + px(5.0), around.center().y), None, Modifiers::none());
    main.run_until_parked();

    // Act
    click(&mut main, selector(format!("{}-filter", heading("file"))));

    // Assert
    assert_eq!((windows.results_window("sorting"), windows.results_window("openList")), (Value::Null, Value::from("columnFilter")));
}

/// Covers FINDFILES-039 and FINDFILES-090: when an edit gives results other lines, those that are sorted by it go to their new places, and others stay.
#[test]
fn rows_when_an_edit_moves_results_should_be_sorted_by_the_new_lines() {
    for (column, expected) in [("line", ["Price.cs:2", "Cart.cs:3"]), ("file", ["Cart.cs:3", "Price.cs:2"])] {
        // Arrange
        let mut files = SolutionOnDisk::new();
        let names = ["Shop/App/Cart.cs", "Shop/App/Price.cs"];
        files.write(names[0], "Total\n");
        files.write(names[1], "\nTotal\n");
        files.add_project("App", &names);
        let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.run(GROUP_BY, &[("grouping", "none")]);
        windows.shell.find("Total", &[]);
        windows.shell.run(SORT_RESULTS, &[("column", column), ("direction", "up")]);
        let before = windows.shown();
        let cart = files.path(names[0]);
        windows.shell.open(&cart);

        // Act
        windows.shell.edit(&cart, (0, 0), "\n\n");
        windows.shell.settle();

        // Assert
        assert_eq!((before, windows.shown()), (vec!["Cart.cs:1".to_owned(), "Price.cs:2".to_owned()], expected.map(str::to_owned).to_vec()), "{column}");
    }
}

/// Covers FINDFILES-090 and AGENTS.md rule 24: while very many results come, rows that stand in another order rest a moment before they are all made anew, and
/// when the search has ended every result has its row.
#[test]
fn rows_when_very_many_results_come_should_rest_before_they_are_made_anew() {
    // Arrange
    let files = many_files(4_000);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.run(GROUP_BY, &[("grouping", "extension")]);
    windows.shell.start_finding("Total", &[]);
    let executor = windows.shell.context.executor();
    let count = || windows.rows().first().and_then(|row| row["count"].as_u64()).unwrap_or_default();
    let mut changes = vec![(executor.now(), 0)];

    // Act
    while value_at(&windows.shell.results(), "/search/status") == "running" && (windows.shell.step() || windows.shell.waits_for_a_time()) {
        let shown = count();
        if changes.last().is_some_and(|(_, known)| *known != shown) {
            changes.push((executor.now(), shown));
        }
    }
    windows.shell.settle();

    // Assert
    // The first rows are few enough to be made at once, and the last ones come when the search has ended.
    let in_the_background: Vec<_> = changes.iter().filter(|(_, shown)| (1_001..8_000).contains(shown)).map(|(time, _)| *time).collect();
    let is_rested = in_the_background.windows(2).all(|pair| pair[1].duration_since(pair[0]) >= Duration::from_millis(100));
    assert!(is_rested, "{changes:?}");
    assert_eq!(count(), 8_000);
}
