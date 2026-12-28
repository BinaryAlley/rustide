//! Integration tests for the groups of the Error List (ERRORLIST-021).

use rustide_commands::CommandOutcome;
use rustide_workspace::{ErrorListEntry, Severity};
use serde_json::{Value, json};

use crate::error_list_shell::{COPY, ENTRIES_STATE, ErrorListShell, click, double_click, homeless, located, press, row_selector, text_in};

/// The command that groups the entries.
const GROUP_BY: &str = "error-list.group-by";

/// The command that collapses and expands a group.
const TOGGLE_GROUP: &str = "error-list.toggle-group";

/// A column, its groups with their numbers of entries, and the order of the entries.
type GroupingCase = (&'static str, &'static [(&'static str, usize)], [&'static str; 5]);

/// Returns an entry of `severity` that says `description`, with `code`, about the file at `path` of `project`.
fn entry((severity, code): (Severity, &str), project: &str, path: &str, description: &str) -> ErrorListEntry {
    ErrorListEntry { code: Some(code.to_owned()), ..located(severity, project, path, 1, description) }
}

/// Returns the shell with five entries, which the list has in the order two, three, one, four, five: by severity, project and path.
fn shell() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([
        entry((Severity::Error, "CS2000"), "beta", "/shop/B.cs", "one"),
        entry((Severity::Error, "CS1000"), "Alpha", "/shop/a.cs", "two"),
        entry((Severity::Error, "CS2000"), "beta", "/other/a.cs", "three"),
        entry((Severity::Warning, "CS1000"), "Alpha", "/shop/a.cs", "four"),
        homeless(Severity::Message, "five"),
    ])
}

/// Returns the groups that the state of the window lists, each with its name, its number of entries and whether it is expanded.
fn groups(shell: &ErrorListShell) -> Vec<Value> {
    let listed = shell.window_state("groups").as_array().cloned().unwrap_or_default();
    listed.iter().map(|group| json!([group.get("name"), group.get("count"), group.get("isExpanded")])).collect()
}

/// Covers ERRORLIST-021: each column makes its groups, in the order of the alphabet or of the severity, those without a value last, and in a group the entries
/// keep their order.
#[test]
fn group_by_when_a_column_is_given_should_put_its_entries_in_groups() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let cases: [GroupingCase; 6] = [
        ("severity", &[("Error", 3), ("Warning", 1), ("Message", 1)], ["two", "three", "one", "four", "five"]),
        ("code", &[("CS1000", 2), ("CS2000", 2), ("No code", 1)], ["two", "four", "three", "one", "five"]),
        ("project", &[("Alpha", 2), ("beta", 2), ("No project", 1)], ["two", "four", "three", "one", "five"]),
        ("path", &[("/other/a.cs", 1), ("/shop/a.cs", 2), ("/shop/B.cs", 1), ("No file", 1)], ["three", "two", "four", "one", "five"]),
        ("file", &[("a.cs", 1), ("a.cs", 2), ("B.cs", 1), ("No file", 1)], ["three", "two", "four", "one", "five"]),
        ("source", &[("Build", 5)], ["two", "three", "one", "four", "five"]),
    ];

    for (column, expected, order) in cases {
        // Act
        let outcome = shell.run(GROUP_BY, &[("column", column)]);

        // Assert
        let named: Vec<Value> = expected.iter().map(|(name, count)| json!([name, count, true])).collect();
        assert_eq!((outcome, groups(&shell)), (CommandOutcome::Completed, named), "column: {column}");
        assert_eq!(shell.descriptions(), order, "column: {column}");
        assert_eq!(shell.state(ENTRIES_STATE).get("grouping"), Some(&json!(column)));
    }
}

/// Covers ERRORLIST-021: the column that the entries are grouped by already ends the groups, and the menu has a check mark at it.
#[test]
fn group_by_when_the_column_is_chosen_again_should_end_the_groups() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let checked = || {
        let menu = shell.window_state("contextMenu").as_array().cloned().unwrap_or_default();
        let grouping = menu.iter().find(|row| text_in(row, "label") == "Grouping").and_then(|row| row.get("rows")).and_then(Value::as_array).cloned();
        let rows = grouping.unwrap_or_default();
        let of = |is_checked: bool| rows.iter().filter(|row| row.get("isChecked") == Some(&json!(is_checked))).map(|row| text_in(row, "label")).collect();
        (of(true), of(false))
    };
    let all = ["Severity", "Code", "Project", "Path", "File", "Source"].map(str::to_owned);
    let before: (Vec<String>, Vec<String>) = checked();

    // Act
    shell.run(GROUP_BY, &[("column", "code")]);
    let grouped: (Vec<String>, Vec<String>) = checked();
    shell.run(GROUP_BY, &[("column", "code")]);

    // Assert
    assert_eq!(before, (Vec::new(), all.to_vec()));
    assert_eq!(grouped.0, ["Code"]);
    assert_eq!((checked(), groups(&shell)), (before, Vec::new()));
    assert_eq!(shell.descriptions(), ["two", "three", "one", "four", "five"]);
}

/// Covers ERRORLIST-021 and ERRORLIST-027: the row of a group says its name and its number. A double-click on it collapses it, which takes its entries off the
/// screen but not out of the state, and the next entry is one that can be seen.
#[test]
fn group_when_double_clicked_should_collapse_and_expand() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run(GROUP_BY, &[("column", "code")]);
    window.run_until_parked();
    let row_count = || shell.window_state("rows").as_array().map_or(0, Vec::len);
    let at_first = (row_count(), shell.window_state("rows").to_string().contains("CS1000 (2)"));

    // Act
    double_click(&mut window, row_selector(0));
    let collapsed = (row_count(), groups(&shell).first().cloned(), shell.descriptions().len());
    shell.run("error-list.next-entry", &[]);
    let next = shell.selected();
    double_click(&mut window, row_selector(0));

    // Assert
    assert_eq!(at_first, (8, true));
    assert_eq!(collapsed, (6, Some(json!(["CS1000", 2, false])), 5));
    assert_eq!((next, row_count()), (vec!["three".to_owned()], 8));
}

/// Covers ERRORLIST-021 and ERRORLIST-025: the row of a group can be selected, is not copied, and Enter collapses it.
#[test]
fn group_when_selected_should_be_no_entry() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run(GROUP_BY, &[("column", "code")]);
    window.run_until_parked();

    // Act
    click(&mut window, row_selector(0));
    let copied = shell.run(COPY, &[]);
    let selected = shell.selected();
    press(&mut window, "enter");
    let by_enter = groups(&shell).first().cloned();
    press(&mut window, "ctrl-a");

    // Assert
    assert_ne!(copied, CommandOutcome::Completed);
    assert_eq!((selected, by_enter), (Vec::new(), Some(json!(["CS1000", 2, false]))));
    assert_eq!(shell.selected(), ["three", "one", "five"]);
}

/// Covers ERRORLIST-021: a collapsed group stays so when a build adds entries, and new groups are expanded.
#[test]
fn group_when_entries_arrive_should_stay_collapsed() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run(GROUP_BY, &[("column", "code")]);
    shell.run(TOGGLE_GROUP, &[("group", "CS1000")]);

    // Act
    shell.publish([entry((Severity::Error, "CS1000"), "Alpha", "/shop/a.cs", "six"), entry((Severity::Error, "CS3000"), "Alpha", "/shop/a.cs", "seven")]);

    // Assert
    let expected = [json!(["CS1000", 3, false]), json!(["CS2000", 2, true]), json!(["CS3000", 1, true]), json!(["No code", 1, true])];
    assert_eq!(groups(&shell), expected);
}

/// Covers ERRORLIST-021 and ERRORLIST-061: a column without groups and a group that there is not are refused, and nothing changes.
#[test]
fn group_commands_when_an_argument_is_unknown_should_refuse_it() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run(GROUP_BY, &[("column", "code")]);
    let before = groups(&shell);

    for (command, name, value) in [(GROUP_BY, "column", "line"), (GROUP_BY, "column", "size"), (TOGGLE_GROUP, "group", "CS7777")] {
        // Act
        let outcome = shell.run(command, &[(name, value)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(value)), "outcome: {outcome:?}");
        assert_eq!(groups(&shell), before);
    }
}
