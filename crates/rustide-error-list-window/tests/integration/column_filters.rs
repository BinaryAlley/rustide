//! Integration tests for the filters of the columns (ERRORLIST-020).

use gpui::VisualTestContext;
use rustide_commands::CommandOutcome;
use rustide_workspace::{ErrorListEntry, Severity};
use serde_json::{Value, json};

use crate::error_list_shell::{ENTRIES_STATE, ErrorListShell, click, heading_selector, located, press, selector};

/// The command that shows or hides the values of a column.
const FILTER: &str = "error-list.set-column-filter";

/// The command that takes back every filter.
const CLEAR_ALL: &str = "error-list.clear-all-filters";

/// The arguments of the command, the entries that it leaves, and the columns that are filtered then.
type FilterStep = (&'static [(&'static str, &'static str)], &'static [&'static str], Value);

/// Returns an entry that says `description`, with `code`, about the file `name` of `project`.
fn entry(description: &str, code: &str, project: &str, name: &str) -> ErrorListEntry {
    ErrorListEntry { code: Some(code.to_owned()), ..located(Severity::Error, project, &format!("/shop/{name}"), 1, description) }
}

/// Returns the shell with four entries.
fn shell() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([
        entry("one", "CS0029", "Alpha", "A.cs"),
        entry("two", "CS0103", "Alpha", "B.cs"),
        entry("three", "CS0103", "Beta", "C.cs"),
        entry("four", "", "Beta", "C.cs"),
    ])
}

/// Returns the columns that the state of the entries calls filtered.
fn filters(shell: &ErrorListShell) -> Value {
    shell.state(ENTRIES_STATE).get("filters").cloned().unwrap_or_default()
}

/// Moves the pointer onto the heading of `column` and clicks its funnel, which opens the list of its values.
fn open_filter(window: &mut VisualTestContext, column: &str) {
    let heading = heading_selector(column);
    let center = window.debug_bounds(heading).map_or_default(|bounds| bounds.center());
    window.simulate_mouse_move(center, None, gpui::Modifiers::none());
    window.run_until_parked();
    click(window, funnel(column));
}

/// Returns the debug selector of the funnel in the heading of `column`.
fn funnel(column: &str) -> &'static str {
    selector(format!("{}-filter", heading_selector(column)))
}

/// Returns the debug selector of the row `index` of the open list.
fn filter_row(index: usize) -> &'static str {
    selector(format!("error-list-filter-row-{index}"))
}

/// Returns the values in the open list, each with its number and whether it is checked.
fn values(shell: &ErrorListShell) -> Vec<Value> {
    let list = shell.window_state("columnFilter");
    let rows = list.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let is_value = |row: &Value| row.get("kind") == Some(&json!("value"));
    rows.iter().filter(|row| is_value(row)).map(|row| json!([row.get("text"), row.get("count"), row.get("isChecked")])).collect()
}

/// Covers ERRORLIST-020 and ERRORLIST-061: a hidden value takes its entries out of the list and out of the counts, filters of several columns work together,
/// and without a value all of the column are meant.
#[test]
fn set_column_filter_when_run_should_hide_and_show_the_entries_with_the_value() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let steps: [FilterStep; 7] = [
        (&[("column", "code"), ("value", "CS0103"), ("isShown", "false")], &["one", "four"], json!(["code"])),
        (&[("column", "file"), ("value", "C.cs"), ("isShown", "false")], &["one"], json!(["code", "file"])),
        (&[("column", "code"), ("isShown", "true")], &["one", "two"], json!(["file"])),
        (&[("column", "file"), ("value", "C.cs"), ("isShown", "true")], &["one", "two", "three", "four"], json!([])),
        (&[("column", "project"), ("isShown", "false")], &[], json!(["project"])),
        (&[("column", "project"), ("value", "Beta"), ("isShown", "true")], &["three", "four"], json!(["project"])),
        (&[("column", "code"), ("value", ""), ("isShown", "false")], &["three"], json!(["code", "project"])),
    ];

    for (arguments, expected, filtered) in steps {
        // Act
        let outcome = shell.run(FILTER, arguments);
        shell.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {arguments:?}");
        assert_eq!((shell.descriptions(), filters(&shell)), (expected.iter().map(|text| (*text).to_owned()).collect(), filtered), "case: {arguments:?}");
    }
}

/// Covers ERRORLIST-020: values that were hidden together stay hidden when a build adds entries, and one that comes new is shown.
#[test]
fn set_column_filter_when_entries_arrive_should_go_on() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run(FILTER, &[("column", "code"), ("isShown", "false")]);
    // It goes on from the choice before, whether that is worked out already or not.
    shell.run(FILTER, &[("column", "code"), ("value", "CS0029"), ("isShown", "true")]);
    shell.settle();
    let before = shell.descriptions();

    // Act
    shell.publish([entry("five", "CS0103", "Alpha", "A.cs"), entry("six", "CS9999", "Alpha", "A.cs")]);
    shell.settle();

    // Assert
    assert_eq!(before, ["one"]);
    assert!(!shell.descriptions().contains(&"five".to_owned()));
    assert!(shell.descriptions().contains(&"six".to_owned()));
}

/// Covers ERRORLIST-020: Clear All Filters takes the filters of the columns back, and is enabled by them.
#[test]
fn clear_all_filters_when_a_column_is_filtered_should_show_its_values() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let is_enabled = || shell.control(CLEAR_ALL).get("isEnabled").cloned();
    let before = is_enabled();
    shell.run(FILTER, &[("column", "code"), ("isShown", "false")]);
    let while_filtered = is_enabled();

    // Act
    shell.run(CLEAR_ALL, &[]);
    shell.settle();

    // Assert
    assert_eq!((before, while_filtered, is_enabled()), (Some(json!(false)), Some(json!(true)), Some(json!(false))));
    assert_eq!((shell.descriptions().len(), filters(&shell)), (4, json!([])));
}

/// Covers ERRORLIST-061: a column that has no filter, a value that no entry has and an answer that is none are refused, and nothing changes.
#[test]
fn set_column_filter_when_an_argument_is_unknown_should_refuse_it() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let cases = [("line", "1", "false", "line"), ("size", "1", "false", "size"), ("code", "XX1", "false", "XX1"), ("code", "CS0029", "perhaps", "perhaps")];

    for (column, value, is_shown, named) in cases {
        // Act
        let outcome = shell.run(FILTER, &[("column", column), ("value", value), ("isShown", is_shown)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(named)), "outcome: {outcome:?}");
        assert_eq!((shell.descriptions().len(), filters(&shell)), (4, json!([])));
    }
    assert!(matches!(shell.run(FILTER, &[("column", "code")]), CommandOutcome::Failed { .. }));
}

/// Covers ERRORLIST-020: the funnel is there under the pointer and while the column is filtered. It opens the list with every value and the number of its
/// entries, whose check boxes hide and show them while it stays open. Clear Filter shows all and closes it.
#[test]
fn funnel_when_clicked_should_open_the_list_of_the_values() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    let is_there_at_first = window.debug_bounds(funnel("code")).is_some();

    // Act
    open_filter(&mut window, "code");
    let opened = values(&shell);
    // The rows above the values are Clear Filter, a line and (Select All).
    click(&mut window, filter_row(5));
    shell.settle();
    let (switched, shown) = (values(&shell), shell.descriptions());
    click(&mut window, filter_row(0));
    shell.settle();

    // Assert
    assert!(!is_there_at_first);
    assert_eq!(opened, [json!(["<blank>", 1, true]), json!(["CS0029", 1, true]), json!(["CS0103", 2, true])]);
    assert_eq!(switched, [json!(["<blank>", 1, true]), json!(["CS0029", 1, true]), json!(["CS0103", 2, false])]);
    assert_eq!(shown, ["one", "four"]);
    assert_eq!((shell.window_state("columnFilter"), shell.descriptions().len()), (Value::Null, 4));
}

/// Covers ERRORLIST-020: Esc closes the list and keeps the filter, whose funnel stays. The column of the severity has one while a button is off.
#[test]
fn mark_when_something_is_filtered_should_stay_in_the_heading() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    open_filter(&mut window, "project");
    click(&mut window, filter_row(3));
    shell.settle();

    // Act
    press(&mut window, "escape");
    let of_severity = window.debug_bounds(funnel("severity")).is_some();
    shell.run("error-list.toggle-messages", &[]);
    window.run_until_parked();

    // Assert
    assert_eq!((shell.window_state("columnFilter"), filters(&shell)), (Value::Null, json!(["project"])));
    assert!(window.debug_bounds(funnel("project")).is_some());
    assert!(!of_severity && window.debug_bounds(funnel("severity")).is_some());
}
