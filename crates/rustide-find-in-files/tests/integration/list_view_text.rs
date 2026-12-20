//! Integration tests for the text that List View shows: its first line, and scrolling to the side (FINDFILES-036, FINDFILES-074, FINDFILES-088). What the
//! tests had to settle: the scroll bar has the debug selector in [`SIDE_BAR`], and the text of a row that of the row with `-text` behind it,
//! whose bounds are those of the letters, also where they are out of view.

use gpui::{Modifiers, Pixels, Point, Quad, ScrollDelta, ScrollEvent, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::value_at,
    results_window::{COPY, place, searched, selected},
    running_line::DESCRIPTION,
    window_shell::{ROWS, SEARCH_RESULTS, WindowShell, bounds_of, click, press, row_selector, selector},
};

/// Switches List View on and off.
const LIST_VIEW: &str = "find-in-files.list-view";

/// The scroll bar for scrolling to the side.
pub(crate) const SIDE_BAR: &str = "find-results-horizontal-scroll-bar";

/// The line that repeats the search of [`searched`].
const REPEATED: &str = "Find all \"Total\", Entire solution";

/// Returns the shell after the search of [`searched`], in List View, and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn as_text() -> Result<(WindowShell, SolutionOnDisk), String> {
    let (windows, files) = searched()?;
    let outcome = windows.shell.run(LIST_VIEW, &[]);
    if outcome == CommandOutcome::Completed { Ok((windows, files)) } else { Err(format!("{LIST_VIEW}: {outcome:?}")) }
}

/// Returns the shell in List View after a search for `Total` in a file whose lines are `lines`, and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn with_lines(lines: &[String]) -> Result<(WindowShell, SolutionOnDisk), String> {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", format!("{}\n", lines.join("\n")));
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let windows = WindowShell::new(Some(&files))?;
    windows.shell.find("Total", &[]);
    windows.shell.run(LIST_VIEW, &[]);
    Ok((windows, files))
}

/// Returns the kind of each row on the screen.
fn kinds(windows: &WindowShell) -> Vec<Value> {
    windows.rows().iter().map(|row| value_at(row, "/kind").clone()).collect()
}

/// Returns the debug selector of the text of the row `index`.
fn text_of_row(index: usize) -> &'static str {
    selector(format!("{}-text", row_selector(index)))
}

/// Scrolls the list by `distance`, to the right and down where it is negative.
pub(crate) fn scroll(window: &mut VisualTestContext, distance: Point<Pixels>) {
    let position = bounds_of(window, ROWS).center();
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(distance), modifiers: Modifiers::none(), ..ScrollEvent::default() });
    window.run_until_parked();
}

/// Covers FINDFILES-036 and FINDFILES-088: the first line of the text repeats the search, and that line does not stand above the list as well. In the table it
/// is the other way around.
#[test]
fn list_view_when_on_should_have_the_line_that_repeats_the_search_as_its_first() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let mut look = || (kinds(&windows).contains(&json!("search")), main.debug_bounds(DESCRIPTION).is_some());
    let in_the_table = look();

    // Act
    windows.shell.run(LIST_VIEW, &[]);

    // Assert
    let first = windows.rows().first().cloned().unwrap_or_default();
    assert_eq!(kinds(&windows), ["search", "result", "result", "result"]);
    assert_eq!((value_at(&first, "/text"), value_at(&first, "/id")), (&json!(REPEATED), &Value::Null), "{first}");
    assert_eq!((in_the_table, look()), ((false, true), (true, false)));
    assert_eq!(windows.results_window("description"), REPEATED);
    windows.shell.run(LIST_VIEW, &[]);
    assert_eq!(look(), in_the_table);
}

/// Covers FINDFILES-072 and FINDFILES-088: the first line stays when nothing was found and when the filters hide everything.
#[test]
fn first_line_when_there_are_no_results_should_still_be_there() {
    // Arrange
    let (windows, _files) = as_text().expect("the shell can be set up");

    // Act
    windows.shell.run(SEARCH_RESULTS, &[("text", "nowhere")]);
    let while_hidden = kinds(&windows);
    windows.shell.find("nowhere", &[]);

    // Assert
    assert_eq!((while_hidden, kinds(&windows)), (vec![json!("search")], vec![json!("search")]));
    assert_eq!(windows.rows()[0]["text"], "Find all \"nowhere\", Entire solution");
}

/// Covers FINDFILES-034 and FINDFILES-088: the first line cannot be selected, neither by a click nor by a key, and goes nowhere.
#[test]
fn first_line_when_clicked_or_reached_by_keys_should_not_be_selected() {
    // Arrange
    let (windows, _files) = as_text().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let is_first_selected = || value_at(&windows.rows()[0], "/isSelected") == true;

    // Act
    click(&mut main, row_selector(0));
    let after_click = (is_first_selected(), selected(&windows), windows.shell.active_document());
    click(&mut main, windows.result_row(1));
    let after_keys = ["up", "up", "home"].map(|keys| {
        press(&mut main, keys);
        (is_first_selected(), selected(&windows), place(&windows).1)
    });

    // Assert
    assert_eq!(after_click, (false, Vec::new(), Value::Null));
    assert_eq!(after_keys, [(); 3].map(|()| (false, vec![0], json!(3))));
}

/// Covers FINDFILES-034 and FINDFILES-088: Copy leaves the first line out, also when everything from the first to the last result is selected.
#[test]
fn copy_when_all_results_are_selected_should_leave_out_the_first_line() {
    // Arrange
    let (windows, _files) = as_text().expect("the shell can be set up");
    let mut main = windows.main.clone();
    click(&mut main, windows.result_row(2));
    press(&mut main, "shift-home");

    // Act
    let outcome = windows.shell.run(COPY, &[]);

    // Assert
    let copied = windows.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    let results: Vec<Value> = windows.rows().iter().filter(|row| row["kind"] == "result").map(|row| row["text"].clone()).collect();
    assert_eq!((outcome, copied.lines().map(Value::from).collect::<Vec<_>>()), (CommandOutcome::Completed, results));
    assert!(windows.rows()[0]["kind"] == "search" && !copied.contains(REPEATED), "{copied}");
}

/// Covers FINDFILES-036 and FINDFILES-074: a line that is longer than the window is reached to its last letter by scrolling to the side, and all lines move
/// together. Without such a line there is nothing to scroll.
#[test]
fn list_view_when_a_line_is_long_should_scroll_to_the_side() {
    // Arrange
    let (mut windows, _files) = with_lines(&[format!("Total {}", "long ".repeat(600)), "Total".to_owned()]).expect("the shell can be set up");
    let main = &mut windows.main;
    let [long, short] = [1, 2].map(text_of_row);
    let has_bar = main.debug_bounds(SIDE_BAR).is_some();
    let view = bounds_of(main, ROWS);
    let before = [long, short].map(|text| bounds_of(main, text));

    // Act
    scroll(main, point(px(-100.0), px(0.0)));
    let after_a_little = [long, short].map(|text| bounds_of(main, text).left());
    scroll(main, point(px(-100_000.0), px(0.0)));
    let at_the_end = bounds_of(main, long);
    scroll(main, point(px(100_000.0), px(0.0)));

    // Assert
    assert!(has_bar, "there is no scroll bar");
    assert!(before[0].size.width > view.size.width, "the line is cut off: {before:?} in {view:?}");
    let moved = [0, 1].map(|line| before[line].left() - after_a_little[line]);
    assert!(moved[0] > px(0.0) && moved[0] == moved[1], "{moved:?}");
    assert!(at_the_end.right() <= view.right() && at_the_end.right() > view.left(), "{at_the_end:?} in {view:?}");
    assert_eq!([long, short].map(|text| bounds_of(main, text)), before);
    let (mut with_short_lines, _other_files) = with_lines(&["Total".to_owned()]).expect("the shell can be set up");
    assert!(with_short_lines.main.debug_bounds(SIDE_BAR).is_none(), "there is a scroll bar for short lines");
}

/// Covers FINDFILES-036 and FINDFILES-041: scrolling to the side goes on working while only the rows in view are made, and the bar goes when no long line is
/// left.
#[test]
fn list_view_when_the_long_line_is_filtered_out_should_not_scroll_any_more() {
    // Arrange
    let mut lines = vec!["Total".to_owned(); 500];
    lines.push(format!("Total {}", "long ".repeat(600)));
    let (windows, _files) = with_lines(&lines).expect("the shell can be set up");
    let mut main = windows.main.clone();
    click(&mut main, windows.result_row(0));
    press(&mut main, "end");
    let has_bar_at_the_end = main.debug_bounds(SIDE_BAR).is_some();
    scroll(&mut main, point(px(-500.0), px(0.0)));

    // Act
    windows.shell.run(SEARCH_RESULTS, &[("text", "nowhere")]);

    // Assert
    assert!(has_bar_at_the_end, "there is no scroll bar");
    assert!(main.debug_bounds(SIDE_BAR).is_none());
    let (first, view) = (bounds_of(&mut main, text_of_row(0)), bounds_of(&mut main, ROWS));
    assert!(first.left() >= view.left(), "the first line is still scrolled away: {first:?} in {view:?}");
}

/// Covers FINDFILES-036: the chosen row has the fill of a selection behind its text only, not over the whole width.
#[test]
fn row_when_selected_should_have_its_fill_behind_the_text_only() {
    // Arrange
    let (windows, _files) = as_text().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let row = windows.result_row(1);
    let around = bounds_of(&mut main, row);
    let quads_in_the_row = |window: &mut VisualTestContext| -> Vec<Quad> {
        let (quads, scale) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        quads
            .into_iter()
            .filter(|quad| around.scale(scale).contains(&quad.bounds.center()) && quad.background.as_solid().is_some_and(|fill| fill.a > 0.0))
            .collect()
    };
    let before = quads_in_the_row(&mut main).len();

    // Act
    click(&mut main, row);

    // Assert
    let text = bounds_of(&mut main, text_of_row(2));
    let (after, scale) = (quads_in_the_row(&mut main), main.update(|window, _| window.scale_factor()));
    let widest = (text.size.width + px(12.0)).scale(scale);
    assert_eq!(selected(&windows), [1]);
    assert!(after.len() > before, "the row has no fill");
    assert!(text.size.width < around.size.width * 0.9, "the text is as wide as the list, not as its letters: {text:?}");
    assert!(after.iter().all(|quad| quad.bounds.size.width <= widest), "wider than the text: {after:?}");
}
