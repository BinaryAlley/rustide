//! Integration tests for the settings that Find in Files shares with Quick Find: the messages in the status bar, and what fills the search text
//! (FINDFILES-060, FINDFILES-077).

use rustide_user_interface::{SettingsRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_NEXT, FIND_PREVIOUS, FindShell, SEARCH, SKIP_FILE, shop, value_at},
    window_shell::WindowShell,
};

/// Whether the status bar says that a search began again.
const SHOW_INFORMATION: &str = "find.show-informational-messages";

/// Whether the status bar says that nothing was found.
const SHOW_WARNINGS: &str = "find.show-warning-messages";

/// Whether the search text is filled from the editor.
const FILL_FROM_EDITOR: &str = "find.fill-from-editor";

/// Runs `command` for `text` in the current document of `shell` and returns what the status bar says then, or `None` when it stayed as it was.
fn message_after(shell: &FindShell, command: &'static str, text: &str) -> Option<String> {
    shell.context.update(|app| StatusMessage::set(app, "untouched"));
    shell.run(command, &[("text", text), ("lookIn", "current-document")]);
    let message = shell.context.read(StatusMessage::text).to_string();
    (message != "untouched").then_some(message)
}

/// Covers FINDFILES-077 and OPTENV-006: each kind of message can be switched off by itself, and what the step did is in the state all the same.
#[test]
fn find_next_when_a_kind_of_message_is_switched_off_should_leave_the_status_bar_alone() {
    for command in [FIND_NEXT, FIND_PREVIOUS, SKIP_FILE] {
        for (shows_information, shows_warnings) in [(true, true), (true, false), (false, true), (false, false)] {
            // Arrange
            let files = shop();
            let shell = FindShell::new(&files).expect("the shell can be set up");
            shell.open(&files.path("Shop/App/Cart.cs"));
            shell.choose_setting(SHOW_INFORMATION, Value::Bool(shows_information));
            shell.choose_setting(SHOW_WARNINGS, Value::Bool(shows_warnings));
            shell.run(command, &[("text", "Total"), ("lookIn", "current-document")]);

            // Act
            let begun_again = message_after(&shell, command, "Total");
            let has_begun_again = value_at(&shell.state(SEARCH), "/step/hasBegunAgain").clone();
            let not_found = message_after(&shell, command, "nowhere");

            // Assert
            let case = format!("{command}, information: {shows_information}, warnings: {shows_warnings}");
            assert_eq!((begun_again.is_some(), not_found.is_some()), (shows_information, shows_warnings), "{case}: {begun_again:?}, {not_found:?}");
            assert_eq!((has_begun_again, value_at(&shell.state(SEARCH), "/step/status")), (json!(true), &json!("notFound")), "{case}");
        }
    }
}

/// Covers FINDFILES-005 and FINDFILES-077: with the setting off the window begins with the last text, whatever is selected in the document.
#[test]
fn find_in_files_when_the_text_is_not_filled_from_the_editor_should_begin_with_the_last_one() {
    for (fills, expected) in [(true, "here"), (false, "Total")] {
        // Arrange
        let files = shop();
        let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.find("Total", &[]);
        let path = files.path("Shop/App/Cart.cs");
        windows.shell.open(&path);
        windows.shell.run("editor.set-selection", &[("path", &path.to_string_lossy()), ("anchor", "10"), ("head", "14")]);
        let selected = windows.shell.selected_text();
        windows.shell.choose_setting(FILL_FROM_EDITOR, Value::Bool(fills));

        // Act
        windows.open_find_window();

        // Assert
        assert_eq!(selected, "here");
        assert_eq!((windows.find_window("text"), windows.find_window("selectedText")), (json!(expected), json!(expected)), "{fills}");
    }
}

/// Covers FINDFILES-060 and FINDFILES-077: the settings are there without Quick Find too.
#[test]
fn create_when_called_should_register_the_settings_for_messages() {
    // Act
    let shell = FindShell::with_settings(None, 0).expect("the shell can be set up");

    // Assert
    let registered = shell.context.read(SettingsRegistry::settings);
    for name in [SHOW_INFORMATION, SHOW_WARNINGS, FILL_FROM_EDITOR] {
        assert!(registered.iter().any(|(known, description)| *known == name && !description.trim().is_empty()), "{name}: {registered:?}");
    }
}
