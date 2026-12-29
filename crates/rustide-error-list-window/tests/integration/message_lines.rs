//! Integration tests for messages of several lines (ERRORLIST-004).

use gpui::px;
use rustide_workspace::Severity;
use serde_json::{Value, json};

use crate::error_list_shell::{
    ENTRIES_STATE, ErrorListShell, ORDERS, bounds_of, cell_selector, click, double_click, homeless, located, look_of, press, row_selector, selector,
};

/// A message of three lines.
const CONFLICT: &str = "found conflicts\n  Alpha 1.0\n  Beta 2.0";

/// Returns the shell with an error that says [`CONFLICT`], an error with one line, and a warning with two lines, in this order.
fn shell() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([
        located(Severity::Error, "Shop", ORDERS, 3, CONFLICT),
        located(Severity::Error, "Shop", ORDERS, 9, "short"),
        homeless(Severity::Warning, "doubtful\r\nsee above"),
    ])
}

/// Returns for each row on the screen, top down, whether it is a further line of a message.
fn further(shell: &ErrorListShell) -> Vec<bool> {
    let rows = shell.window_state("rows").as_array().cloned().unwrap_or_default();
    rows.iter().map(|row| row.get("isFurtherLine") == Some(&json!(true))).collect()
}

/// Covers ERRORLIST-004, ERRORLIST-029 and ERRORLIST-064: every line of a message is shown in the column of the description, in rows of one height, with the
/// other cells beside the first one only. Such an entry has no triangle.
#[test]
fn rows_when_a_message_has_several_lines_should_show_all_of_them() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    assert_eq!(shell.cells("description"), ["found conflicts", "  Alpha 1.0", "  Beta 2.0", "short", "doubtful", "see above"]);
    assert_eq!(shell.cells("line"), ["3", "", "", "9", "", ""]);
    assert_eq!(further(&shell), [false, true, true, false, false, true]);
    let rows = [0, 1, 2, 3].map(|index| bounds_of(&mut window, row_selector(index)));
    assert!(rows.iter().zip(rows.iter().skip(1)).all(|(above, below)| above.bottom() == below.top() && above.size == below.size), "{rows:?}");
    let [first, second] = [0, 1].map(|index| bounds_of(&mut window, cell_selector(index, "description")));
    assert!((first.left() - second.left()).abs() < px(1.0), "{first:?}, {second:?}");
    assert!(window.debug_bounds(selector(format!("{}-fold", row_selector(0)))).is_none(), "a message of several lines has a triangle");
}

/// Covers ERRORLIST-004 with ERRORLIST-041 and ERRORLIST-060: the lines are no entries, so they are not counted and automation reads every entry once.
#[test]
fn entries_when_a_message_has_several_lines_should_count_it_once() {
    // Arrange
    let shell = shell().expect("the shell can be set up");

    // Act
    let state = shell.state(ENTRIES_STATE);

    // Assert
    assert_eq!(shell.descriptions(), [CONFLICT, "short", "doubtful\r\nsee above"]);
    assert_eq!(state.get("entryCount"), Some(&json!(3)));
    assert_eq!(state.pointer("/counts/errors/shown"), Some(&json!(2)), "{:?}", state.get("counts"));
}

/// Covers ERRORLIST-004: a click on a further line selects the entry, whose fill covers all its lines, and a double-click opens it.
#[test]
fn click_when_on_a_further_line_should_be_one_on_the_entry() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    let plain = look_of(&mut window, row_selector(3)).0;

    // Act
    click(&mut window, row_selector(2));
    let selected = shell.selected();
    let fills = [0, 1, 2, 3].map(|index| look_of(&mut window, row_selector(index)).0);
    double_click(&mut window, row_selector(1));

    // Assert
    assert_eq!(selected, [CONFLICT]);
    let [first, second, third, other] = fills;
    assert_ne!(first, plain, "the entry has no fill");
    assert_eq!((second, third, other), (first, first, plain));
    assert_eq!(shell.active_document().map(|(path, line, _)| (path.display().to_string(), line)), Some((ORDERS.to_owned(), 2)));
}

/// Covers ERRORLIST-004: the keys go from entry to entry, over the further lines, in both directions.
#[test]
fn arrow_keys_when_a_message_has_several_lines_should_go_over_them() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.select(CONFLICT, "only");

    for (key, expected) in [("down", "short"), ("down", "doubtful\r\nsee above"), ("down", "doubtful\r\nsee above"), ("up", "short"), ("up", CONFLICT)] {
        // Act
        press(&mut window, key);

        // Assert
        assert_eq!(shell.selected(), [expected], "key: {key}");
    }
}

/// Covers ERRORLIST-004 with ERRORLIST-016, ERRORLIST-021 and ERRORLIST-018: the lines stay below their entry when the list is sorted and grouped, go with it
/// when a severity is hidden, and are not there while the column of the description is hidden.
#[test]
fn rows_when_the_list_is_arranged_should_keep_the_lines_below_their_entry() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let _window = shell.open_window();
    let described = || shell.cells("description");

    // Act
    shell.run("error-list.toggle-errors", &[]);
    shell.settle();
    let without_errors = described();
    shell.run("error-list.toggle-errors", &[]);
    shell.run("error-list.sort", &[("column", "line"), ("direction", "down")]);
    shell.settle();
    let sorted = described();
    shell.run("error-list.group-by", &[("column", "severity")]);
    shell.settle();
    let grouped: Vec<String> = described().into_iter().filter(|text| !text.is_empty()).collect();
    shell.run("error-list.toggle-column", &[("column", "description")]);
    shell.settle();
    let hidden = further(&shell);

    // Assert
    assert_eq!(without_errors, ["doubtful", "see above"]);
    for (name, shown) in [("sorted", &sorted), ("grouped", &grouped)] {
        assert!(shown.windows(3).any(|three| three == ["found conflicts", "  Alpha 1.0", "  Beta 2.0"]), "{name}: {shown:?}");
        assert!(shown.windows(2).any(|two| two == ["doubtful", "see above"]), "{name}: {shown:?}");
    }
    assert!(!hidden.is_empty() && !hidden.contains(&true), "{hidden:?}");
}

/// Covers ERRORLIST-004 and ERRORLIST-040: among 10,000 entries a message with more lines than are shown draws only the rows in view.
#[test]
fn rows_when_a_message_has_very_many_lines_should_draw_only_those_in_view() {
    // Arrange
    let long = vec!["a line"; 5_000].join("\n");
    let others = (0..10_000).map(|number| homeless(Severity::Warning, &format!("warning {number}")));
    let mut shell = ErrorListShell::with_entries(others.chain([homeless(Severity::Error, &long)])).expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();
    press(&mut window, "end");
    let selected = shell.window_state("rows").as_array().map_or(0, Vec::len);
    press(&mut window, "home");

    // Assert
    let rows = shell.window_state("rows").as_array().cloned().unwrap_or_default();
    assert!((1..200).contains(&selected) && (3..200).contains(&rows.len()), "{selected} and {} rows are drawn", rows.len());
    assert!(rows.iter().all(|row| row.get("description").and_then(Value::as_str) == Some("a line")), "{rows:?}");
}
