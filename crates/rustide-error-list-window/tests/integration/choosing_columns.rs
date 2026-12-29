//! Integration tests for choosing the columns (ERRORLIST-018).

use rustide_commands::CommandOutcome;
use rustide_user_interface::{Setting, SettingsRegistry};
use rustide_workspace::{ErrorListEntry, Severity};
use serde_json::{Value, json};

use crate::error_list_shell::{COPY, ENTRIES_STATE, ErrorListShell, ORDERS, heading_selector, located, text_in};

/// The command that shows and hides a column.
const TOGGLE: &str = "error-list.toggle-column";

/// Returns the shell with one entry of a tool.
fn shell() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([ErrorListEntry { tool: Some("Csc".to_owned()), ..located(Severity::Error, "Shop", ORDERS, 12, "an error") }])
}

/// Returns the shell with an entry of the tool `Zeta` and one of the tool `Alpha`, in this order.
fn shell_with_two_tools() -> Result<ErrorListShell, String> {
    let of_tool = |tool: &str, line: u32, description: &str| ErrorListEntry {
        tool: Some(tool.to_owned()),
        ..located(Severity::Error, "Shop", ORDERS, line, description)
    };
    ErrorListShell::with_entries([of_tool("Zeta", 1, "first"), of_tool("Alpha", 2, "second")])
}

/// Returns the ids of the columns shown, left to right.
fn columns(shell: &ErrorListShell) -> Vec<String> {
    shell.window_state("columns").as_array().cloned().unwrap_or_default().iter().map(|column| text_in(column, "column")).collect()
}

/// Covers ERRORLIST-018: the columns that are hidden at first stand in the order of the menu once they are shown, with what they are about, and a column of
/// the first ones can be hidden.
#[test]
fn toggle_column_when_run_should_show_and_hide_the_column() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    let before = columns(&shell);

    // Act
    for column in ["path", "column", "source", "tool", "project"] {
        assert_eq!(shell.run(TOGGLE, &[("column", column)]), CommandOutcome::Completed, "column: {column}");
    }
    window.run_until_parked();

    // Assert
    assert_eq!(before, ["severity", "code", "description", "project", "file", "line"]);
    assert_eq!(columns(&shell), ["severity", "code", "description", "path", "file", "line", "column", "source", "tool"]);
    for (column, expected) in [("path", ORDERS), ("column", "1"), ("source", "Build"), ("tool", "Csc")] {
        assert_eq!(shell.cells(column), [expected], "column: {column}");
    }
    assert!(window.debug_bounds(heading_selector("project")).is_none());
    shell.run(TOGGLE, &[("column", "path")]);
    assert!(!columns(&shell).contains(&"path".to_owned()));
}

/// Covers ERRORLIST-018, ERRORLIST-022 and ERRORLIST-045: the search and the copy go by the columns that are shown.
#[test]
fn toggle_column_when_searching_and_copying_should_change_what_counts() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run("error-list.search", &[("text", "csc")]);
    let without = shell.descriptions();

    // Act
    shell.run(TOGGLE, &[("column", "tool")]);
    let with = shell.descriptions();
    shell.run("error-list.select-all", &[]);
    shell.run(COPY, &[]);

    // Assert
    assert_eq!((without, with), (Vec::new(), vec!["an error".to_owned()]));
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    assert_eq!(copied, "Error\tCS0103\tan error\tShop\tOrders.cs\t12\tCsc");
}

/// Covers ERRORLIST-018 and AGENTS.md rule 30: the menu has every column in the order of the spec with a check mark for those shown. Project Rank and Category
/// have nothing to show yet and say so.
#[test]
fn context_menu_when_read_should_list_the_columns() {
    // Arrange
    let shell = shell().expect("the shell can be set up");

    // Act
    let menu = shell.window_state("contextMenu").as_array().cloned().unwrap_or_default();
    let rows = menu.first().and_then(|row| row.get("rows")).and_then(Value::as_array).cloned().unwrap_or_default();

    // Assert
    let listed: Vec<Value> = rows.iter().map(|row| json!([text_in(row, "label"), row.get("isChecked"), row.get("isImplemented")])).collect();
    let expected = [
        json!(["Severity", true, true]),
        json!(["Code", true, true]),
        json!(["Description", true, true]),
        json!(["Project", true, true]),
        json!(["Project Rank", null, false]),
        json!(["Path", false, true]),
        json!(["File", true, true]),
        json!(["Line", true, true]),
        json!(["Column", false, true]),
        json!(["Source", false, true]),
        json!(["Category", null, false]),
        json!(["Tool", false, true]),
    ];
    assert_eq!(listed, expected);
    for command in ["error-list.show-project-rank", "error-list.show-category"] {
        assert!(matches!(shell.run(command, &[]), CommandOutcome::NotImplemented { .. }), "command: {command}");
    }
}

/// Covers ERRORLIST-061: a column that is none, and no column at all, are refused, and nothing changes.
#[test]
fn toggle_column_when_the_column_is_unknown_should_refuse_it() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let before = columns(&shell);

    // Act
    let unknown = ["size", "", "Tool"].map(|column| (column, shell.run(TOGGLE, &[("column", column)])));
    let missing = shell.run(TOGGLE, &[]);

    // Assert
    for (column, outcome) in unknown {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(column)), "column: {column}, outcome: {outcome:?}");
    }
    assert!(matches!(missing, CommandOutcome::Failed { .. }), "outcome: {missing:?}");
    assert_eq!(columns(&shell), before);
}

/// A command with its arguments, the column that it goes by, and the entries in their order after it.
type Step = (&'static str, &'static [(&'static str, &'static str)], &'static str, &'static [&'static str]);

/// Covers ERRORLIST-018 with ERRORLIST-016, ERRORLIST-020 and ERRORLIST-021: the entries stay sorted, grouped and filtered by a column that is hidden.
#[test]
fn toggle_column_when_the_list_is_arranged_by_the_column_should_leave_the_arrangement() {
    // Arrange
    let steps: [Step; 3] = [
        ("error-list.sort", &[("column", "tool"), ("direction", "up")], "tool", &["second", "first"]),
        ("error-list.set-column-filter", &[("column", "tool"), ("value", "Alpha"), ("isShown", "false")], "tool", &["first"]),
        ("error-list.group-by", &[("column", "code")], "code", &["first", "second"]),
    ];

    for (command, arguments, column, expected) in steps {
        let shell = shell_with_two_tools().expect("the shell can be set up");
        if column == "tool" {
            shell.run(TOGGLE, &[("column", column)]);
        }
        let outcome = shell.run(command, arguments);
        shell.settle();
        let arranged = |field: &str| shell.state(ENTRIES_STATE).get(field).cloned().unwrap_or_default();
        let before = (shell.descriptions(), ["sorting", "filters", "grouping"].map(arranged));

        // Act
        shell.run(TOGGLE, &[("column", column)]);
        shell.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "command: {command}");
        assert_eq!(before.0, expected, "command: {command}");
        assert_eq!((shell.descriptions(), ["sorting", "filters", "grouping"].map(arranged)), before, "command: {command}");
        assert!(!columns(&shell).contains(&column.to_owned()), "command: {command}");
    }
}

/// Covers ERRORLIST-018: the settings keep which columns are shown, those hidden at first apart from the others, and the list follows the settings, as it does
/// when Rustide starts again.
#[test]
fn toggle_column_when_run_should_keep_the_choice_in_the_settings() {
    // Arrange
    let setting = Setting { name: "error-list.columns", default: Value::Null, description: "" };
    let shell = shell().expect("the shell can be set up");
    shell.run(TOGGLE, &[("column", "tool")]);
    shell.run(TOGGLE, &[("column", "code")]);
    let kept: Value = shell.context.read(|app| SettingsRegistry::get(app, &setting));
    let mut restarted = self::shell().expect("the shell can be set up");

    // Act
    restarted.context.update(|app| SettingsRegistry::set(app, &setting, kept.clone()));
    let mut window = restarted.open_window();

    // Assert
    assert_eq!((kept.get("shown"), kept.get("hidden")), (Some(&json!(["tool"])), Some(&json!(["code"]))));
    assert_eq!(columns(&restarted), ["severity", "description", "project", "file", "line", "tool"]);
    assert!(window.debug_bounds(heading_selector("tool")).is_some() && window.debug_bounds(heading_selector("code")).is_none());
}
