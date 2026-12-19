//! Integration tests for the severity buttons of the Error List's window (ERRORLIST-010 to ERRORLIST-012, ERRORLIST-023).

use gpui::{Modifiers, point, px};
use rustide_user_interface::{ActiveTheme, Setting, SettingsRegistry, to_color};
use rustide_workspace::Severity;
use serde_json::{Value, json};

use crate::error_list_shell::{ENTRIES_STATE, ErrorListShell, click, control_selector, homeless, look_of, text_in};

/// The buttons: the command, the name of the setting, the severity and the two forms of its word.
const BUTTONS: [(&str, &str, Severity, [&str; 2]); 3] = [
    ("error-list.toggle-errors", "error-list.show-errors", Severity::Error, ["Error", "Errors"]),
    ("error-list.toggle-warnings", "error-list.show-warnings", Severity::Warning, ["Warning", "Warnings"]),
    ("error-list.toggle-messages", "error-list.show-messages", Severity::Message, ["Message", "Messages"]),
];

/// Returns the setting `name` of the Error List, which is on unless the user turned it off.
const fn setting(name: &'static str) -> Setting<bool> {
    Setting { name, default: true, description: "" }
}

/// Covers ERRORLIST-011: the number and the word, also while the button is off.
#[test]
fn button_text_when_entries_come_and_the_severity_is_hidden_should_count_them() {
    for (command, _, severity, [singular, plural]) in BUTTONS {
        // Arrange
        let mut shell = ErrorListShell::new().expect("the shell can be set up");
        shell.open_solution();
        shell.source.begin_run(1);
        let text = |shown: &ErrorListShell| text_in(&shown.control(command), "text");

        // Act
        let none = text(&shell);
        shell.publish([homeless(severity, "first")]);
        let one = text(&shell);
        shell.run(command, &[]);
        let one_hidden = text(&shell);
        shell.run(command, &[]);
        shell.publish([homeless(severity, "second")]);
        let two = text(&shell);
        shell.run(command, &[]);
        let hidden = text(&shell);
        shell.publish([homeless(severity, "third")]);
        let more_hidden = text(&shell);

        // Assert
        let expected = [
            format!("0 {plural}"),
            format!("1 {singular}"),
            format!("0 of 1 {singular}"),
            format!("2 {plural}"),
            format!("0 of 2 {plural}"),
            format!("0 of 3 {plural}"),
        ];
        assert_eq!([none, one, one_hidden, two, hidden, more_hidden], expected, "command: {command}");
    }
}

/// Covers ERRORLIST-011: without entries there is nothing to hide, so the text stays the same.
#[test]
fn button_text_when_the_severity_is_hidden_and_has_no_entries_should_be_the_plain_zero() {
    for (command, _, _, [_, plural]) in BUTTONS {
        // Arrange
        let shell = ErrorListShell::new().expect("the shell can be set up");

        // Act
        shell.run(command, &[]);

        // Assert
        let button = shell.control(command);
        assert_eq!((text_in(&button, "text"), button.get("isChecked")), (format!("0 {plural}"), Some(&json!(false))), "command: {command}");
    }
}

/// Covers ERRORLIST-010 and ERRORLIST-012: a click hides the entries of the severity, remembers that, and takes the checked look away; another brings all back.
#[test]
fn click_when_on_a_severity_button_should_turn_the_severity_around() {
    for (command, name, ..) in BUTTONS {
        // Arrange
        let added = BUTTONS.map(|(_, entry_name, severity, _)| homeless(severity, entry_name));
        let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
        let mut window = shell.open_window();
        let checked_fill = shell.context.read(|app| to_color(ActiveTheme::of(app).colors.toolbar_checked_fill));
        let mut observed = Vec::new();

        // Act
        for _ in 0..3 {
            // A button under the pointer has another look.
            window.simulate_mouse_move(point(px(1.0), px(1.0)), None, Modifiers::none());
            window.run_until_parked();
            let has_checked_look = look_of(&mut window, control_selector(command)).0 == Some(checked_fill);
            let is_set = shell.context.read(|app| SettingsRegistry::get(app, &setting(name)));
            observed.push((shell.cells("description"), is_set, text_in(&shell.control(command), "isChecked"), has_checked_look));
            click(&mut window, control_selector(command));
        }

        // Assert
        let all: Vec<String> = BUTTONS.iter().map(|(_, entry_name, ..)| (*entry_name).to_owned()).collect();
        let others = all.iter().filter(|other| *other != name).cloned().collect();
        let shown = (all, true, "true".to_owned(), true);
        assert_eq!(observed, [shown.clone(), (others, false, "false".to_owned(), false), shown], "command: {command}");
    }
}

/// Covers ERRORLIST-012: the window follows the settings, whoever changes them.
#[test]
fn window_when_a_setting_changes_should_follow_it() {
    // Arrange
    let added = BUTTONS.map(|(_, name, severity, _)| homeless(severity, name));
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
    let _window = shell.open_window();
    let before = shell.cells("description");

    for (command, name, ..) in BUTTONS {
        // Act
        shell.context.update(|app| SettingsRegistry::set(app, &setting(name), false));
        shell.context.run_until_parked();

        // Assert
        assert!(before.contains(&name.to_owned()), "setting: {name}");
        assert_eq!(shell.control(command).get("isChecked"), Some(&json!(false)), "setting: {name}");
        assert!(!shell.cells("description").contains(&name.to_owned()), "setting: {name}");
    }
    assert_eq!(shell.window_state("message"), json!("No entry matches the filters."));
}

/// Covers ERRORLIST-012: a failing build does not switch the errors on again.
#[test]
fn entries_when_errors_arrive_while_they_are_hidden_should_stay_hidden() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([homeless(Severity::Warning, "warning")]).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.run("error-list.toggle-errors", &[]);

    // Act
    shell.source.begin_run(2);
    shell.publish([homeless(Severity::Error, "broken"), homeless(Severity::Error, "also broken"), homeless(Severity::Warning, "warning")]);

    // Assert
    let errors = shell.control("error-list.toggle-errors");
    assert_eq!(shell.cells("description"), ["warning"]);
    assert_eq!((text_in(&errors, "text"), errors.get("isChecked")), ("0 of 2 Errors".to_owned(), Some(&json!(false))));
}

/// Covers ERRORLIST-023: what is hidden is neither lost nor left out of the totals, and comes back as it was.
#[test]
fn entries_when_hidden_and_shown_again_should_be_the_same_as_before() {
    // Arrange
    let shell = ErrorListShell::with_entries(BUTTONS.map(|(_, name, severity, _)| homeless(severity, name))).expect("the shell can be set up");
    let before = shell.entries();

    // Act
    for (command, ..) in BUTTONS {
        shell.run(command, &[]);
    }
    let while_hidden = shell.state(ENTRIES_STATE);
    for (command, ..) in BUTTONS {
        shell.run(command, &[]);
    }

    // Assert
    let counts: Vec<Value> = ["errors", "warnings", "messages"].map(|severity| while_hidden["counts"][severity].clone()).to_vec();
    assert_eq!(while_hidden["entryCount"], json!(0));
    assert_eq!(counts, [json!({ "shown": 0, "total": 1 }), json!({ "shown": 0, "total": 1 }), json!({ "shown": 0, "total": 1 })]);
    assert_eq!((before.len(), shell.entries()), (3, before));
}
