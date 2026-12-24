//! Unit tests for the shell's states.

use std::{path::PathBuf, rc::Rc};

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{Command, CommandId, MenuCommandRow, MenuItem};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{
    CommandDispatcher, CommandHandler, DocumentWell, SolutionService, StateRegistry, StatusMessage, menu_rows_state, register_shell_commands,
    register_shell_states,
};

#[test]
fn register_shell_states_when_nothing_is_open_should_show_the_status_menus_and_no_solution() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let solution = context.update(|app| app.new(|_| SolutionService::new(options)));
    context
        .update(|app| {
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents)
        })
        .expect("the commands are new");

    // Act
    let registered = context.update(|app| {
        StatusMessage::set(app, "Ready");
        register_shell_states(app, &solution)
    });
    let twice = context.update(|app| register_shell_states(app, &solution));

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(twice, Err("shell.status-bar"));
    assert_eq!(context.read(|app| StateRegistry::read(app, "shell.status-bar")), Some(json!({ "text": "Ready" })));
    assert_eq!(context.read(|app| StateRegistry::read(app, "workspace.solution")), Some(Value::Null));
    let menus = context.read(|app| StateRegistry::read(app, "shell.menus")).unwrap_or_default();
    let file_menu = menus.get(0).cloned().unwrap_or_default();
    assert_eq!(file_menu.get("label"), Some(&json!("File")));
    let open_menu =
        file_menu.get("rows").and_then(|rows| rows.as_array()).and_then(|rows| rows.iter().find(|row| row.get("label") == Some(&json!("Open")))).cloned();
    let open_rows = open_menu.and_then(|menu| menu.get("rows").cloned()).unwrap_or_default();
    assert!(
        open_rows.as_array().is_some_and(|rows| rows.iter().any(|row| row.get("command") == Some(&json!("file.open-project-solution"))
            && row.get("shortcut") == Some(&json!("Ctrl+Shift+O"))
            && row.get("isEnabled") == Some(&json!(true)))),
        "rows: {open_rows}"
    );
}

/// Covers NOTDONE-005, NOTDONE-006 and the edge cases of specs/shell/not-implemented-marking.md.
#[test]
fn menu_rows_state_when_rows_run_commands_should_say_whether_each_command_is_implemented() {
    // Arrange
    let context = TestAppContext::single();
    context
        .update(|app| {
            let handler: CommandHandler = Rc::new(|_, _| Ok(()));
            CommandDispatcher::register(app, Command::new(CommandId::new("test.implemented"), "Implemented"), Some(handler))?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.without-handler"), "Clone"), None)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.not-implemented"), "Print...").not_implemented(), None)
        })
        .expect("the ids are new");
    let items = vec![
        MenuItem::Command(CommandId::new("test.implemented")),
        MenuItem::Command(CommandId::new("test.not-implemented")),
        MenuItem::DisabledCommand(CommandId::new("test.implemented")),
        MenuItem::DisabledCommand(CommandId::new("test.not-implemented")),
        MenuItem::Command(CommandId::new("test.unregistered")),
        MenuItem::Command(CommandId::new("test.without-handler")),
        MenuItem::Separator,
    ];

    // Act
    let state = context.read(|app| menu_rows_state(&items, app));

    // Assert
    let marks: Vec<Option<&Value>> = state.as_array().map_or_else(Vec::new, |rows| rows.iter().map(|row| row.get("isImplemented")).collect());
    let (implemented, not_implemented) = (json!(true), json!(false));
    assert_eq!(
        marks,
        [Some(&implemented), Some(&not_implemented), Some(&implemented), Some(&not_implemented), Some(&not_implemented), Some(&not_implemented), None,],
        "an available command with no handler is not implemented, and a separator carries no mark: {state}"
    );
}

/// Covers SENEST-006: a row that only informs has its text and no command, and says nothing about being implemented.
#[test]
fn menu_rows_state_when_a_row_only_informs_should_show_its_label_and_no_command() {
    // Arrange
    let context = TestAppContext::single();
    let row = MenuCommandRow::new(CommandId::new("test.command")).with_own_label("Active: One".to_owned()).informing();

    // Act
    let state = context.read(|app| menu_rows_state(&[MenuItem::CommandRow(row)], app));

    // Assert
    assert_eq!(state, json!([{ "kind": "information", "label": "Active: One" }]));
}

/// Covers NOTDONE-002 and NOTDONE-006.
#[test]
fn menu_rows_state_when_rows_open_submenus_should_say_implemented_exactly_when_a_command_row_inside_is() {
    // Arrange
    let context = TestAppContext::single();
    context
        .update(|app| {
            let handler: CommandHandler = Rc::new(|_, _| Ok(()));
            CommandDispatcher::register(app, Command::new(CommandId::new("test.implemented"), "Implemented"), Some(handler))?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.without-handler"), "Clone"), None)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.not-implemented"), "Print...").not_implemented(), None)
        })
        .expect("the ids are new");
    let items = vec![
        MenuItem::Submenu {
            label: "All Not Implemented",
            items: vec![
                MenuItem::Command(CommandId::new("test.not-implemented")),
                MenuItem::Separator,
                MenuItem::Submenu { label: "Deeper", items: vec![MenuItem::DisabledCommand(CommandId::new("test.without-handler"))] },
            ],
        },
        MenuItem::Submenu {
            label: "One Implemented",
            items: vec![
                MenuItem::Command(CommandId::new("test.not-implemented")),
                MenuItem::Submenu { label: "Deeper", items: vec![MenuItem::Command(CommandId::new("test.implemented"))] },
            ],
        },
        MenuItem::Submenu { label: "Empty", items: Vec::new() },
    ];

    // Act
    let state = context.read(|app| menu_rows_state(&items, app));

    // Assert
    let mark = |index: usize| state.get(index).and_then(|row| row.get("isImplemented")).cloned();
    assert_eq!(mark(0), Some(json!(false)), "every command row inside, at any depth, is not implemented: {state}");
    assert_eq!(mark(1), Some(json!(true)), "one command row two levels down is implemented: {state}");
    assert_eq!(mark(2), Some(json!(false)), "a submenu with no command rows offers nothing that works: {state}");
    let deeper_row = state.pointer("/0/rows/2/rows/0/isImplemented").cloned();
    assert_eq!(deeper_row, Some(json!(false)), "the rows inside a submenu carry their own mark: {state}");
}

/// Covers NOTDONE-006.
#[test]
fn register_shell_states_when_menus_are_read_should_mark_the_file_menu_rows_by_their_commands() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let solution = context.update(|app| app.new(|_| SolutionService::new(options)));
    context
        .update(|app| {
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents)
        })
        .expect("the commands are new");

    // Act
    context.update(|app| register_shell_states(app, &solution)).expect("the states are new");

    // Assert
    let menus = context.read(|app| StateRegistry::read(app, "shell.menus")).unwrap_or_default();
    let file_rows = menus.pointer("/0/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let row_with = |key: &str, value: &str| file_rows.iter().find(|row| row.get(key) == Some(&json!(value))).cloned().unwrap_or_default();
    assert_eq!(row_with("command", "file.clone-repository").get("isImplemented"), Some(&json!(false)), "rows: {menus}");
    assert_eq!(row_with("command", "file.exit").get("isImplemented"), Some(&json!(true)), "rows: {menus}");
    let open_menu = row_with("label", "Open");
    assert_eq!(open_menu.get("isImplemented"), Some(&json!(true)), "Project/Solution... inside it is implemented: {open_menu}");
    let open_rows = open_menu.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let open_mark = |command: &str| open_rows.iter().find(|row| row.get("command") == Some(&json!(command))).and_then(|row| row.get("isImplemented")).cloned();
    assert_eq!(open_mark("file.open-project-solution"), Some(json!(true)), "rows: {open_menu}");
    assert_eq!(open_mark("file.open-folder"), Some(json!(false)), "rows: {open_menu}");
}

/// Covers NOTDONE-002 and NOTDONE-006: each menu of the menu strip says whether its title is drawn red.
#[test]
fn register_shell_states_when_menus_are_read_should_mark_each_menu_by_whether_a_command_row_in_it_is_implemented() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let solution = context.update(|app| app.new(|_| SolutionService::new(options)));
    context
        .update(|app| {
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents)
        })
        .expect("the commands are new");

    // Act
    context.update(|app| register_shell_states(app, &solution)).expect("the states are new");

    // Assert
    let menus = context.read(|app| StateRegistry::read(app, "shell.menus")).unwrap_or_default();
    let menu_mark = |label: &str| {
        menus
            .as_array()
            .and_then(|all_menus| all_menus.iter().find(|menu| menu.get("label") == Some(&json!(label))))
            .and_then(|menu| menu.get("isImplemented"))
            .cloned()
    };
    assert_eq!(menu_mark("File"), Some(json!(true)), "Exit and Project/Solution... work: {menus}");
    assert_eq!(menu_mark("Edit"), Some(json!(true)), "Undo and Redo work: {menus}");
    assert_eq!(menu_mark("Git"), Some(json!(false)), "a menu with no rows offers nothing that works: {menus}");
    let every_menu_is_marked = menus.as_array().is_some_and(|all_menus| all_menus.iter().all(|menu| menu.get("isImplemented").is_some_and(Value::is_boolean)));
    assert!(every_menu_is_marked, "menus: {menus}");
}

/// Covers FILECMD-025 and FILECMD-041: a row shows its command's label as it is now, dimmed or not.
#[test]
fn menu_rows_state_when_a_command_has_a_computed_label_should_show_it() {
    // Arrange
    let context = TestAppContext::single();
    let id = CommandId::new("test.naming");
    context
        .update(|app| {
            let handler: CommandHandler = Rc::new(|_, _| Ok(()));
            CommandDispatcher::register(app, Command::new(id, "Save Selected Items"), Some(handler))
        })
        .expect("the id is new");
    context.update(|app| CommandDispatcher::set_label(app, id, Rc::new(|_| "Save Customer.cs".into())));
    let items = [MenuItem::Command(id), MenuItem::DisabledCommand(id)];

    // Act
    let state = context.read(|app| menu_rows_state(&items, app));

    // Assert
    let labels: Vec<Option<&Value>> = state.as_array().map_or_else(Vec::new, |rows| rows.iter().map(|row| row.get("label")).collect());
    assert_eq!(labels, [Some(&json!("Save Customer.cs")), Some(&json!("Save Customer.cs"))], "rows: {state}");
}
