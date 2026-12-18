//! Integration tests for the choices behind the Error List's severity buttons (ERRORLIST-012).

use std::fs;

use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::file_command_shell::FileCommandShell;

/// The choice behind each button: the command, the field of the state and the setting.
const CHOICES: [(&str, &str, &str); 3] = [
    ("error-list.toggle-errors", "showsErrors", "error-list.show-errors"),
    ("error-list.toggle-warnings", "showsWarnings", "error-list.show-warnings"),
    ("error-list.toggle-messages", "showsMessages", "error-list.show-messages"),
];

/// Returns whether each severity is shown, as the state says.
fn shown(shell: &FileCommandShell) -> Vec<Value> {
    let state = shell.state("error-list.entries");
    CHOICES.iter().map(|(_, field, _)| state.get(field).cloned().unwrap_or_default()).collect()
}

#[test]
fn toggle_when_run_should_change_its_setting_only() {
    for (index, (command, _, name)) in CHOICES.into_iter().enumerate() {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let before = shown(&shell);

        // Act
        shell.run(command, &[]);

        // Assert
        let expected: Vec<Value> = (0..CHOICES.len()).map(|other| json!(other != index)).collect();
        assert_eq!((before, shown(&shell)), (vec![json!(true); 3], expected), "command: {command}");
        let kept = shell.context.read(|app| SettingsRegistry::get(app, &Setting { name, default: true, description: "" }));
        assert!(!kept, "{name} was not changed");
        assert!(shell.context.read(SettingsRegistry::settings).iter().any(|(registered, _)| *registered == name), "{name} is not registered");
    }
}

#[test]
fn entries_when_the_settings_file_hides_a_severity_should_follow_it() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a folder can be made");
    fs::write(folder.path().join("settings.json"), r#"{ "error-list.show-warnings": false }"#).expect("the file can be written");

    // Act
    shell.context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));
    shell.settle();

    // Assert
    assert_eq!(shown(&shell), [json!(true), json!(false), json!(true)]);
}
