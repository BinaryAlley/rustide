//! Integration tests for the details of an entry (ERRORLIST-029).

use rustide_commands::CommandOutcome;
use rustide_workspace::{ErrorListEntry, Severity};
use serde_json::{Value, json};

use crate::error_list_shell::{
    COPY, ENTRIES_STATE, ErrorListShell, ORDERS, SELECT_ALL, bounds_of, cell_selector, click, double_click, heading_selector, homeless, located, numbered,
    press, row_selector, selector,
};

/// The command that shows and hides the details.
const TOGGLE: &str = "error-list.toggle-details";

/// A description of three lines.
const CONFLICT: &str = "found conflicts\n  Alpha 1.0\n  Beta 2.0";

/// Another one, of two lines.
const DOUBT: &str = "very doubtful\nsee above";

/// Returns the shell with an error that says [`CONFLICT`], an error with one short line, and a warning that says [`DOUBT`], in this order.
fn shell() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([homeless(Severity::Error, CONFLICT), homeless(Severity::Error, "short"), homeless(Severity::Warning, DOUBT)])
}

/// Runs the command for the entry that says `text`, and lets the list show it.
fn toggle(shell: &ErrorListShell, text: &str) -> CommandOutcome {
    let outcome = shell.run(TOGGLE, &[("entry", &shell.id_of(text))]);
    shell.settle();
    outcome
}

/// Returns what each row on the screen is, top down: the text of a line of details, or `-` for every other row.
fn rows(shell: &ErrorListShell) -> Vec<String> {
    let rows = shell.window_state("rows").as_array().cloned().unwrap_or_default();
    rows.iter().map(|row| row.get("details").and_then(Value::as_str).unwrap_or("-").to_owned()).collect()
}

/// Returns the debug selector of the triangle in the row `index`.
fn triangle(index: usize) -> &'static str {
    selector(format!("{}-fold", row_selector(index)))
}

/// Covers ERRORLIST-029 and ERRORLIST-061: the lines of the description stand below its row until the command runs again, for several entries at once.
#[test]
fn toggle_details_when_run_should_show_and_hide_the_lines() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let _window = shell.open_window();
    let told = || shell.entries().iter().map(|entry| entry.get("isShowingDetails").cloned()).collect::<Vec<_>>();
    let before = (rows(&shell), told());

    // Act
    let outcomes = [toggle(&shell, DOUBT), toggle(&shell, CONFLICT)];
    let (both, both_told) = (rows(&shell), told());
    toggle(&shell, CONFLICT);

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(before, (vec!["-".to_owned(); 3], vec![Some(json!(false)), None, Some(json!(false))]));
    assert_eq!(both, ["-", "found conflicts", "  Alpha 1.0", "  Beta 2.0", "-", "-", "very doubtful", "see above"]);
    assert_eq!(both_told, [Some(json!(true)), None, Some(json!(true))]);
    assert_eq!(rows(&shell), ["-", "-", "-", "very doubtful", "see above"]);
}

/// Covers ERRORLIST-029 and ERRORLIST-061: an entry with nothing more to show, one that is not there and none at all are refused.
#[test]
fn toggle_details_when_there_are_none_should_say_so() {
    // Arrange
    let shell = shell().expect("the shell can be set up");

    // Act
    let outcomes = [toggle(&shell, "short"), shell.run(TOGGLE, &[("entry", "999999")]), shell.run(TOGGLE, &[])];

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())), "{outcomes:?}");
    assert!(shell.entries().iter().all(|entry| entry.get("isShowingDetails") != Some(&json!(true))));
}

/// Covers ERRORLIST-029: only entries with more to show have the triangle, before the glyph. A click on it shows and hides the lines, selects nothing and
/// opens nothing.
#[test]
fn triangle_when_clicked_should_show_and_hide_the_details() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    let drawn = [0, 1, 2].map(|index| window.debug_bounds(triangle(index)).is_some());
    let (mark, cell) = (bounds_of(&mut window, triangle(0)), bounds_of(&mut window, cell_selector(0, "severity")));

    // Act
    click(&mut window, triangle(0));
    shell.settle();
    let shown = rows(&shell).len();
    let selected = shell.selected();
    click(&mut window, triangle(0));
    shell.settle();

    // Assert
    assert_eq!(drawn, [true, false, true]);
    assert!(mark.right() <= cell.center().x, "triangle {mark:?}, cell {cell:?}");
    assert_eq!((shown, rows(&shell).len()), (6, 3));
    assert_eq!((selected, shell.active_document()), (Vec::<String>::new(), None));
}

/// Covers ERRORLIST-029: Right shows and Left hides the details of the entry selected last, also while the column of the glyph is hidden.
#[test]
fn left_and_right_when_pressed_should_turn_the_details() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run("error-list.toggle-column", &[("column", "severity")]);
    window.run_until_parked();
    shell.select(CONFLICT, "only");

    let steps = [("left", 3), ("right", 6), ("right", 6), ("ctrl-left", 6), ("left", 3), ("down", 3), ("right", 3)];
    for (index, (key, expected)) in steps.into_iter().enumerate() {
        // Act
        press(&mut window, key);
        shell.settle();

        // Assert
        assert_eq!(rows(&shell).len(), expected, "step {index}: {key}");
    }
}

/// Covers ERRORLIST-029: the lines cannot be selected. A click leaves the selection, and the keys pass over them in both directions.
#[test]
fn details_when_shown_should_be_passed_over_by_the_keys() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    toggle(&shell, CONFLICT);
    toggle(&shell, DOUBT);
    shell.select(CONFLICT, "only");

    // Act
    double_click(&mut window, row_selector(2));
    let after_click = (shell.selected(), rows(&shell).len());

    // Assert
    assert_eq!(after_click, (vec![CONFLICT.to_owned()], 8));
    for (key, expected) in [("down", "short"), ("up", CONFLICT), ("end", DOUBT), ("end", DOUBT), ("down", DOUBT), ("up", "short"), ("home", CONFLICT)] {
        press(&mut window, key);
        assert_eq!(shell.selected(), [expected], "key: {key}");
    }
}

/// Covers ERRORLIST-029 with ERRORLIST-027 and ERRORLIST-045: the lines are no entries. They are not copied and not counted.
#[test]
fn details_when_shown_should_not_be_copied_or_counted() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let copied = || {
        shell.run(SELECT_ALL, &[]);
        shell.run(COPY, &[]);
        shell.context.read_from_clipboard().and_then(|item| item.text())
    };
    let before = (copied(), shell.state(ENTRIES_STATE).get("counts").cloned());

    // Act
    toggle(&shell, CONFLICT);

    // Assert
    assert_eq!((copied(), shell.state(ENTRIES_STATE).get("counts").cloned()), before);
    assert_eq!(shell.descriptions(), [CONFLICT, "short", DOUBT]);
}

/// Covers ERRORLIST-029 with ERRORLIST-016 and ERRORLIST-021: the lines stay below their entry when the list is sorted and grouped, and go with it when its
/// group is collapsed. The row of a group tells its text.
#[test]
fn details_when_the_list_is_arranged_should_stay_with_their_entry() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let _window = shell.open_window();
    toggle(&shell, DOUBT);

    // Act
    shell.run("error-list.sort", &[("column", "severity"), ("direction", "down")]);
    shell.settle();
    let sorted = rows(&shell);
    shell.run("error-list.group-by", &[("column", "severity")]);
    shell.settle();
    let grouped = rows(&shell);
    let names = shell.cells("group");
    let warnings = shell.window_state("groups").as_array().into_iter().flatten().find(|group| group.get("name") == Some(&json!("Warning"))).cloned();
    let identity = warnings.and_then(|group| group.get("group").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default();
    shell.run("error-list.toggle-group", &[("group", &identity)]);
    shell.settle();

    // Assert
    assert_eq!(sorted, ["-", "very doubtful", "see above", "-", "-"]);
    assert!(grouped.windows(3).any(|three| three == ["-", "very doubtful", "see above"]), "{grouped:?}");
    assert!(names.contains(&"Warning (1)".to_owned()), "{names:?}");
    assert_eq!(rows(&shell), vec!["-"; 4], "group: {identity}");
}

/// Covers ERRORLIST-029: the details stay when entries are added, and are not there for the entries of the next build.
#[test]
fn details_when_entries_come_and_go_should_stay_with_their_entry_only() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let _window = shell.open_window();
    toggle(&shell, CONFLICT);

    // Act
    shell.publish([homeless(Severity::Message, "added")]);
    let after_adding = rows(&shell).len();
    shell.source.begin_run(2);
    shell.publish([homeless(Severity::Error, CONFLICT)]);

    // Assert
    assert_eq!((after_adding, rows(&shell)), (7, vec!["-".to_owned()]));
}

/// Covers ERRORLIST-029: a line goes across all columns, further right than the glyph of its entry, and is as tall as a row.
#[test]
fn details_when_drawn_should_go_across_the_columns() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, &format!("{} end", "wide ".repeat(40)))]).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    click(&mut window, triangle(0));
    shell.settle();
    window.run_until_parked();

    // Assert
    let [entry, line] = [0, 1].map(|index| bounds_of(&mut window, row_selector(index)));
    let text = bounds_of(&mut window, selector(format!("{}-text", cell_selector(1, "severity"))));
    assert_eq!((line.size, line.top()), (entry.size, entry.bottom()));
    assert!(text.left() >= bounds_of(&mut window, heading_selector("code")).left(), "{text:?}");
    assert!(text.right() > bounds_of(&mut window, heading_selector("code")).right(), "{text:?}");
}

/// Covers ERRORLIST-029 and ERRORLIST-040: with 10,000 entries only the rows in view are drawn, those of details among them.
#[test]
fn details_when_there_are_many_entries_should_draw_only_the_rows_in_view() {
    // Arrange
    let long = vec!["a line"; 5_000].join("\n");
    let first: ErrorListEntry = located(Severity::Error, "Alpha", ORDERS, 1, &long);
    let mut shell = ErrorListShell::with_entries(numbered(9_999).chain([first])).expect("the shell can be set up");
    let window = shell.open_window();
    let id = shell.part(0, 1).first().and_then(|entry| entry.get("id")).map(Value::to_string).unwrap_or_default();
    let is_first = shell.part(0, 1).first().and_then(|entry| entry.get("description")) == Some(&json!(long));

    // Act
    let outcome = shell.run(TOGGLE, &[("entry", &id)]);
    shell.settle();
    window.run_until_parked();

    // Assert
    assert!(is_first, "the entries are in the order of their projects");
    assert_eq!(outcome, CommandOutcome::Completed);
    let drawn = rows(&shell);
    assert!(drawn.len() > 2 && drawn.len() < 200, "{} rows are drawn", drawn.len());
    assert!(drawn.iter().skip(1).all(|line| line == "a line"), "{drawn:?}");
}
