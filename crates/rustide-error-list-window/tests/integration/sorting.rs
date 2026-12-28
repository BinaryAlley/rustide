//! Integration tests for sorting by the columns (ERRORLIST-016).

use gpui::{Modifiers, VisualTestContext};
use rustide_commands::CommandOutcome;
use rustide_workspace::{ErrorListEntry, Severity};
use serde_json::{Value, json};

use crate::error_list_shell::{ENTRIES_STATE, ErrorListShell, click, click_with, heading_selector, homeless, located, selector};

/// The command that sorts.
const SORT: &str = "error-list.sort";

/// Returns the shell with five entries, which the list has in the order one, two, three, four, five.
fn shell() -> Result<ErrorListShell, String> {
    let with_code = |code: &str, entry: ErrorListEntry| ErrorListEntry { code: Some(code.to_owned()), ..entry };
    ErrorListShell::with_entries([
        with_code("cs2000", located(Severity::Error, "Alpha", "/shop/B.cs", 100, "one")),
        with_code("CS1000", located(Severity::Error, "Alpha", "/shop/C.cs", 9, "two")),
        with_code("CS2000", located(Severity::Error, "beta", "/shop/A.cs", 20, "three")),
        with_code("CS1000", located(Severity::Warning, "beta", "/shop/A.cs", 3, "four")),
        homeless(Severity::Message, "five"),
    ])
}

/// Returns the sorting that the state of the entries tells.
fn sorting(shell: &ErrorListShell) -> Value {
    shell.state(ENTRIES_STATE).get("sorting").cloned().unwrap_or_default()
}

/// Returns whether the heading of `column` shows that the rows are sorted by it in the direction `direction`.
fn has_mark(window: &mut VisualTestContext, column: &str, direction: &str) -> bool {
    window.debug_bounds(selector(format!("{}-sorted-{direction}", heading_selector(column)))).is_some()
}

/// Covers ERRORLIST-016: numbers sort as numbers, texts without regard to capitals, the glyph by the severity, and equal ones keep the order of the list in
/// both directions.
#[test]
fn sort_when_a_column_is_given_should_order_the_entries_by_it() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let cases = [
        ("line", "up", ["five", "four", "two", "three", "one"]),
        ("line", "down", ["one", "three", "two", "four", "five"]),
        ("code", "up", ["five", "two", "four", "one", "three"]),
        ("code", "down", ["one", "three", "two", "four", "five"]),
        ("project", "down", ["three", "four", "one", "two", "five"]),
        ("file", "up", ["five", "three", "four", "one", "two"]),
        ("description", "up", ["five", "four", "one", "three", "two"]),
        ("severity", "down", ["five", "four", "one", "two", "three"]),
        ("severity", "none", ["one", "two", "three", "four", "five"]),
    ];

    for (column, direction, expected) in cases {
        // Act
        let outcome = shell.run(SORT, &[("column", column), ("direction", direction)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {column} {direction}");
        assert_eq!(shell.descriptions(), expected, "case: {column} {direction}");
        let told = if direction == "none" { json!([]) } else { json!([{ "column": column, "direction": direction }]) };
        assert_eq!(sorting(&shell), told, "case: {column} {direction}");
    }
}

/// Covers ERRORLIST-016 and ERRORLIST-061: a column that is added decides between the entries that the ones before leave equal, and can be taken away again.
#[test]
fn sort_when_a_column_is_added_should_order_the_equal_entries_by_it() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run(SORT, &[("column", "code"), ("direction", "up")]);

    // Act
    shell.run(SORT, &[("column", "line"), ("direction", "up"), ("isAdded", "true")]);
    let by_both = (shell.descriptions(), sorting(&shell));
    shell.run(SORT, &[("column", "code"), ("direction", "none"), ("isAdded", "true")]);

    // Assert
    let columns = json!([{ "column": "code", "direction": "up" }, { "column": "line", "direction": "up" }]);
    assert_eq!(by_both, (["five", "four", "two", "three", "one"].map(str::to_owned).to_vec(), columns));
    assert_eq!(sorting(&shell), json!([{ "column": "line", "direction": "up" }]));
}

/// Covers ERRORLIST-061: what is no column, direction or answer is refused with what there is, and nothing changes.
#[test]
fn sort_when_an_argument_is_unknown_should_refuse_it() {
    // Arrange
    let shell = shell().expect("the shell can be set up");

    for arguments in [[("column", "size"), ("direction", "up")], [("column", "line"), ("direction", "sideways")], [("isAdded", "perhaps"), ("direction", "up")]]
    {
        // Act
        let outcome = shell.run(SORT, &[[("column", "line")].as_slice(), arguments.as_slice()].concat());

        // Assert
        let (_, unknown) = arguments.into_iter().find(|(_, value)| ["size", "sideways", "perhaps"].contains(value)).unwrap_or_default();
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(unknown)), "outcome: {outcome:?}");
        assert_eq!(sorting(&shell), json!([]));
    }
}

/// Covers ERRORLIST-016: a click sorts, the next one turns the order around, and the third gives back the order of the list. The heading shows it.
#[test]
fn click_when_on_a_heading_should_sort_turn_around_and_end() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    let mut seen = Vec::new();

    for _ in 0..3 {
        // Act
        click(&mut window, heading_selector("line"));
        seen.push((shell.descriptions().first().cloned().unwrap_or_default(), has_mark(&mut window, "line", "up"), has_mark(&mut window, "line", "down")));
    }

    // Assert
    assert_eq!(seen, [("five".to_owned(), true, false), ("one".to_owned(), false, true), ("one".to_owned(), false, false)]);
    assert_eq!(sorting(&shell), json!([]));
}

/// Covers ERRORLIST-016: Shift adds a column behind the others and turns it around, and a click without it sorts by one column only.
#[test]
fn click_when_shift_is_held_should_add_the_column() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, heading_selector("code"));

    // Act
    click_with(&mut window, heading_selector("line"), Modifiers::shift());
    let added = sorting(&shell);
    click_with(&mut window, heading_selector("line"), Modifiers::shift());
    let turned = (sorting(&shell), has_mark(&mut window, "code", "up"), has_mark(&mut window, "line", "down"));
    click(&mut window, heading_selector("line"));

    // Assert
    assert_eq!(added, json!([{ "column": "code", "direction": "up" }, { "column": "line", "direction": "up" }]));
    assert_eq!(turned, (json!([{ "column": "code", "direction": "up" }, { "column": "line", "direction": "down" }]), true, true));
    assert_eq!(sorting(&shell), json!([{ "column": "line", "direction": "up" }]));
}

/// Covers ERRORLIST-020 and ERRORLIST-022: an order is no filter, and a search keeps it.
#[test]
fn sort_when_the_filters_are_cleared_should_stay() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run(SORT, &[("column", "line"), ("direction", "up")]);
    let can_clear = shell.control("error-list.clear-all-filters").get("isEnabled").cloned();
    shell.run("error-list.search", &[("text", "cs")]);
    let searched = shell.descriptions();

    // Act
    shell.run("error-list.clear-all-filters", &[]);

    // Assert
    assert_eq!(can_clear, Some(json!(false)));
    assert_eq!(searched, ["four", "two", "three", "one"]);
    assert_eq!(shell.descriptions(), ["five", "four", "two", "three", "one"]);
}
