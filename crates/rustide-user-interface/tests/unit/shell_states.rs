//! Unit tests for the shell's states.

use std::path::PathBuf;

use gpui::{AppContext as _, TestAppContext};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{DocumentWell, SolutionService, StateRegistry, StatusMessage, register_shell_commands, register_shell_states};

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
