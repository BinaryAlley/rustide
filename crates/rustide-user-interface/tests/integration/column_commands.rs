//! Integration tests for the commands that arrange the columns of a list without a window (LISTCOL-011).

use std::{cell::Cell, rc::Rc};

use gpui::{App, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, CommandDispatcher, Setting, SettingsRegistry, register_column_commands};
use serde_json::{Value, json};

/// The setting of the list.
const SETTING: Setting<ColumnArrangement> = Setting { name: "lines.columns", default: ColumnArrangement::DEFAULT, description: "The columns." };

/// The command that moves a column.
const MOVE: &str = "lines.move-column";

/// The command that changes a width.
const SET_WIDTH: &str = "lines.set-column-width";

/// Returns the columns of a list that shows one of two tables. The first column of each stays when `is_first_fixed`.
fn columns(is_first_fixed: bool) -> ArrangedColumns {
    ArrangedColumns {
        move_command: (CommandId::new(MOVE), "Move Column"),
        width_command: (CommandId::new(SET_WIDTH), "Set Column Width"),
        setting: SETTING,
        tables: &[&["name", "size", "age"], &["port", "host"]],
        is_first_fixed,
    }
}

/// Registers the setting and the commands of `columns`, and returns how often the owner was told that one runs.
#[expect(clippy::expect_used, reason = "a registration that fails must fail the test that needs it")]
fn register(columns: ArrangedColumns, app: &mut App) -> Rc<Cell<usize>> {
    let runs = Rc::new(Cell::new(0_usize));
    let counted = Rc::clone(&runs);
    SettingsRegistry::register(app, &SETTING).expect("the setting is new");
    register_column_commands(app, columns, move |_| counted.set(counted.get().saturating_add(1))).expect("the commands are new");
    runs
}

/// Runs `command` with `arguments`.
fn run(app: &mut App, command: &'static str, arguments: &[(&'static str, &str)]) -> Result<(), String> {
    let given = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, (*value).to_owned()));
    match CommandDispatcher::run(CommandId::new(command), &given, app) {
        CommandOutcome::Completed => Ok(()),
        CommandOutcome::Failed { message } => Err(message),
        other @ (CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } | CommandOutcome::NotImplemented { .. } | CommandOutcome::Unknown) => {
            Err(format!("{other:?}"))
        }
    }
}

/// Returns what is kept in the settings.
fn kept(app: &App) -> Value {
    serde_json::to_value(SettingsRegistry::get(app, &SETTING)).unwrap_or_default()
}

/// Covers LISTCOL-011: a column is moved before another one, or to the end.
#[test]
fn move_column_when_run_should_keep_the_order() {
    let cases = [
        (vec![("column", "age"), ("before", "name")], ["age", "name", "size"]),
        (vec![("column", "name")], ["size", "age", "name"]),
        (vec![("column", "size"), ("before", "size")], ["name", "size", "age"]),
    ];
    for (arguments, expected) in cases {
        TestAppContext::single().update(|app| {
            // Arrange
            let runs = register(columns(false), app);

            // Act
            run(app, MOVE, &arguments).expect("the column can be moved");

            // Assert
            let order = SettingsRegistry::get(app, &SETTING).order_of(&["name", "size", "age"]);
            let names: Vec<&str> = order.into_iter().filter_map(|index| ["name", "size", "age"].get(index).copied()).collect();
            assert_eq!((names, runs.get()), (expected.to_vec(), 1), "{arguments:?}");
        });
    }
}

/// Covers LISTCOL-011: moving a column of one table leaves the order of the other one.
#[test]
fn move_column_when_the_list_has_two_tables_should_keep_both_orders() {
    TestAppContext::single().update(|app| {
        // Arrange
        register(columns(false), app);

        // Act
        run(app, MOVE, &[("column", "age"), ("before", "name")]).expect("the column can be moved");
        run(app, MOVE, &[("column", "host"), ("before", "port")]).expect("the column can be moved");

        // Assert
        let arrangement = SettingsRegistry::get(app, &SETTING);
        assert_eq!((arrangement.order_of(&["name", "size", "age"]), arrangement.order_of(&["port", "host"])), (vec![2, 0, 1], vec![1, 0]));
    });
}

/// Covers LISTCOL-011: the width is kept.
#[test]
fn set_column_width_when_run_should_keep_the_width() {
    for (given, expected) in [("120", 120.0), ("0", 0.0), ("10000", 10_000.0), ("80.5", 80.5)] {
        TestAppContext::single().update(|app| {
            // Arrange
            let runs = register(columns(true), app);

            // Act
            run(app, SET_WIDTH, &[("column", "size"), ("width", given)]).expect("the width can be set");

            // Assert
            assert_eq!((kept(app).get("widths").cloned(), runs.get()), (Some(json!({ "size": expected })), 1));
        });
    }
}

/// Covers LISTCOL-009, LISTCOL-011 and AGENTS.md rule 30: what cannot be done is refused with a message and changes nothing.
#[test]
fn commands_when_the_arguments_make_no_sense_should_refuse() {
    let cases = [
        (MOVE, vec![], "column"),
        (MOVE, vec![("column", "weight")], "weight"),
        (MOVE, vec![("column", "age"), ("before", "weight")], "weight"),
        (MOVE, vec![("column", "age"), ("before", "port")], "port"),
        (MOVE, vec![("column", "name")], "name"),
        (MOVE, vec![("column", "age"), ("before", "name")], "name"),
        (SET_WIDTH, vec![("width", "80")], "column"),
        (SET_WIDTH, vec![("column", "size")], "width"),
        (SET_WIDTH, vec![("column", "weight"), ("width", "80")], "weight"),
        (SET_WIDTH, vec![("column", "size"), ("width", "wide")], "wide"),
        (SET_WIDTH, vec![("column", "size"), ("width", "NaN")], "NaN"),
        (SET_WIDTH, vec![("column", "size"), ("width", "inf")], "inf"),
        (SET_WIDTH, vec![("column", "size"), ("width", "-1")], "-1"),
        (SET_WIDTH, vec![("column", "size"), ("width", "10001")], "10001"),
    ];
    for (command, arguments, named) in cases {
        TestAppContext::single().update(|app| {
            // Arrange
            register(columns(true), app);
            let before = kept(app);

            // Act
            let outcome = run(app, command, &arguments);

            // Assert
            let message = outcome.expect_err("it is refused");
            assert!(message.contains(named), "{command} {arguments:?}: {message}");
            assert_eq!(kept(app), before, "{command} {arguments:?}");
        });
    }
}

/// Covers LISTCOL-008 and LISTCOL-011: locked widths stay, and the order does not.
#[test]
fn commands_when_the_widths_are_locked_should_only_move() {
    TestAppContext::single().update(|app| {
        // Arrange
        register(columns(false), app);
        SettingsRegistry::set(app, &SETTING, ColumnArrangement::DEFAULT.with_toggled_lock());

        // Act
        let sized = run(app, SET_WIDTH, &[("column", "size"), ("width", "80")]);
        let moved = run(app, MOVE, &[("column", "size"), ("before", "name")]);

        // Assert
        assert!(sized.is_err_and(|message| message.contains("locked")));
        assert_eq!((moved, SettingsRegistry::get(app, &SETTING).order_of(&["name", "size", "age"])), (Ok(()), vec![1, 0, 2]));
    });
}
