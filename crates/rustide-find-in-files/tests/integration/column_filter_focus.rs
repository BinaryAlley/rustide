//! Integration tests for where the keyboard is after the list of a column's values (FINDFILES-089), and for that list while the results change.

use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use rustide_user_interface::to_color;
use serde_json::{Value, json};

use crate::{
    find_shell::{many_files, value_at},
    results_menu::heading,
    results_window::{searched, selected},
    window_shell::{SEARCH_RESULTS, WindowShell, bounds_of, click, press},
};

/// Opens the list of the values of a column.
const SHOW_COLUMN_FILTER: &str = "find-in-files.show-column-filter";

/// Opens the list of the values of File.
fn open_list(windows: &WindowShell) {
    assert_eq!(windows.shell.run(SHOW_COLUMN_FILTER, &[("column", "file")]), CommandOutcome::Completed);
    windows.main.run_until_parked();
}

/// Returns how many dots of an outline are painted at the edges of the heading of File.
fn dots(windows: &WindowShell) -> usize {
    let mut main = windows.main.clone();
    let color = to_color(Theme::dark().colors.focus_outline);
    let around = bounds_of(&mut main, heading("file"));
    let (quads, scale) = main.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let area = around.scale(scale);
    quads.iter().filter(|quad| quad.background.as_solid() == Some(color) && area.contains(&quad.bounds.center())).count()
}

/// Covers FINDFILES-089: after Esc the heading has a dotted outline until the keyboard goes into the list, and with groups Down goes to the first result and
/// not to the first group.
#[test]
fn heading_when_the_list_was_closed_should_have_an_outline_until_down_goes_to_a_result() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let before = dots(&windows);
    open_list(&windows);

    // Act
    press(&mut main, "escape");
    let after_escape = dots(&windows);
    press(&mut main, "down");

    // Assert
    assert!(before == 0 && after_escape > 20, "{before} dots before, and {after_escape} after Esc");
    assert_eq!((dots(&windows), selected(&windows)), (0, vec![0]));
}

/// Covers FINDFILES-089: a click on a row takes the keyboard from the heading, so that Down goes on from that row.
#[test]
fn heading_when_a_row_is_clicked_should_lose_the_keyboard() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    open_list(&windows);
    press(&mut main, "escape");

    // Act
    click(&mut main, windows.result_row(1));

    // Assert
    assert_eq!((dots(&windows), selected(&windows)), (0, vec![1]));
}

/// Covers FINDFILES-089: the values of the open list follow the results of a search that comes meanwhile, and what is typed for the list stays out of them.
#[test]
fn list_when_something_else_is_found_should_have_the_values_of_that() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    open_list(&windows);
    let count =
        || value_at(&windows.results_window("columnFilter"), "/rows").as_array().map_or(0, |rows| rows.iter().filter(|row| row["kind"] == "value").count());
    let before = count();

    // Act
    press(&mut windows.main.clone(), "x");
    windows.shell.find("class", &[]);
    windows.main.run_until_parked();

    // Assert
    assert_eq!((before, count(), windows.results_window("searchText")), (2, 1, json!("")));
}

/// Covers FINDFILES-089: without a window with results there is nothing to list, and the command says so.
#[test]
fn show_column_filter_when_nothing_was_searched_should_refuse() {
    // Arrange
    let windows = WindowShell::new(None).expect("the shell can be set up");

    // Act
    let outcome = windows.shell.run(SHOW_COLUMN_FILTER, &[("column", "file")]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{outcome:?}");
    assert_eq!(windows.results_window("columnFilter"), Value::Null);
}

/// Covers FINDFILES-072 and FINDFILES-089: a text in the search box goes with the filters of the columns when these are cleared.
#[test]
fn clear_all_filters_when_there_is_a_text_too_should_take_both_back() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(SEARCH_RESULTS, &[("text", "int")]);
    windows.shell.run("find-in-files.filter-column", &[("column", "extension"), ("value", ".cs"), ("isShown", "false")]);
    let before = windows.shown().len();

    // Act
    let outcome = windows.shell.run("find-in-files.clear-all-filters", &[]);

    // Assert
    assert_eq!((before, outcome, windows.shown().len(), windows.results_window("searchText")), (0, CommandOutcome::Completed, 3, json!("")));
}

/// Covers FINDFILES-089 and AGENTS.md rule 24: hiding all of very many files goes on in the background, and what is chosen meanwhile comes after it.
#[test]
fn filter_column_when_there_are_very_many_files_should_hide_them_in_the_background() {
    // Arrange
    let files = many_files(5_100);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Price", &[]);
    let filter = |pairs: &[(&str, &str)]| windows.shell.start("find-in-files.filter-column", pairs);

    // Act
    let hidden = filter(&[("column", "file"), ("isShown", "false")]);
    let at_once = windows.results_window("columnFilters");
    let refused = filter(&[("column", "extension"), ("value", ".cs"), ("isShown", "false")]);
    windows.shell.settle();
    let after_both = windows.shown();
    let again = [filter(&[("column", "file"), ("isShown", "true")]), filter(&[("column", "file"), ("isShown", "false")])];
    let cleared = windows.shell.run("find-in-files.clear-all-filters", &[]);
    windows.shell.settle();

    // Assert
    assert_eq!((hidden, at_once), (CommandOutcome::Completed, json!([])));
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!((after_both.len(), again, cleared), (0, [CommandOutcome::Completed, CommandOutcome::Completed], CommandOutcome::Completed));
    assert!(!windows.shown().is_empty() && windows.results_window("columnFilters") == json!([]));
}
