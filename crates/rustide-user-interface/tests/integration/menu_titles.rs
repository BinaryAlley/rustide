//! Integration tests for how the titles of the menu strip are written (OPTENV-021, with MENUBAR-001): as they are named, or in capitals when the user has
//! switched the title case off.

use gpui::VisualTestContext;
use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    file_command_shell::FileCommandShell,
    options_shell::{bounds_of, click, drawn},
};

/// The setting of the page Environment > General, as the settings file names it.
const TITLE_CASE: &str = "environment.title-case-menu-bar";

/// Gives the setting the value `value`, as the options window does.
fn choose(shell: &FileCommandShell, value: Value) {
    let setting = Setting { name: TITLE_CASE, default: Value::Null, description: "" };
    shell.context.update(|app| SettingsRegistry::set(app, &setting, value));
    shell.context.run_until_parked();
}

/// Returns the label and the title of every menu, and the rows of all of them, as the state `shell.menus` has them.
fn menus_of(shell: &FileCommandShell) -> (Vec<(String, String)>, Vec<Value>) {
    let state = shell.state("shell.menus");
    let menus: Vec<&Value> = state.as_array().into_iter().flatten().collect();
    let text = |menu: &Value, field: &str| menu.get(field).and_then(Value::as_str).unwrap_or_default().to_owned();
    (
        menus.iter().map(|menu| (text(menu, "label"), text(menu, "title"))).collect(),
        menus.iter().map(|menu| menu.get("rows").cloned().unwrap_or_default()).collect(),
    )
}

/// Covers OPTENV-021 and MENUBAR-001: each menu says what the strip draws as its title, which is its name until the user switches the title case off and
/// its name in capitals then. The name and the rows stay as they are.
#[test]
fn shell_menus_when_the_title_case_is_switched_should_write_the_titles_in_capitals_or_as_named() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let (at_first, rows_at_first) = menus_of(&shell);

    for (value, is_in_capitals) in [(json!(false), true), (json!(true), false), (json!("off"), false)] {
        // Act
        choose(&shell, value.clone());

        // Assert
        let (menus, rows) = menus_of(&shell);
        for (label, title) in &menus {
            let expected = if is_in_capitals { label.to_uppercase() } else { label.clone() };
            assert_eq!(title, &expected, "{value}");
        }
        assert_eq!(rows, rows_at_first, "{value}: the rows of the menus stay as they are");
        assert_eq!(menus.iter().map(|(label, _)| label).collect::<Vec<_>>(), at_first.iter().map(|(label, _)| label).collect::<Vec<_>>(), "{value}");
    }
    assert!(at_first.iter().any(|(label, _)| label == "File"), "{at_first:?}");
    assert!(at_first.iter().all(|(label, title)| label == title), "the titles are as named at first: {at_first:?}");
}

/// Covers OPTENV-021: the strip draws the titles anew as soon as the setting changes, and a title in capitals opens its menu like any other.
#[test]
fn set_when_the_title_case_is_switched_off_should_draw_the_titles_in_capitals_at_once() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let is_drawn = |shown: &mut VisualTestContext, title: &str| bounds_of(shown, &format!("menu-strip-title-{title}")).is_some();
    let at_first = (is_drawn(&mut window, "File"), is_drawn(&mut window, "FILE"));

    // Act
    choose(&shell, json!(false));
    window.run_until_parked();
    let in_capitals = (is_drawn(&mut window, "File"), is_drawn(&mut window, "FILE"));
    let title = drawn(&mut window, "menu-strip-title-FILE");
    let item = drawn(&mut window, "menu-strip-File");
    click(&mut window, "menu-strip-File");
    let is_menu_open = bounds_of(&mut window, "menu-0").is_some();
    choose(&shell, json!(true));
    window.run_until_parked();

    // Assert
    assert_eq!((at_first, in_capitals), ((true, false), (false, true)));
    assert!(item.contains(&title.center()) && title.size.width <= item.size.width, "the title fits its place in the strip: {title:?} in {item:?}");
    assert!(is_menu_open, "the menu opens below a title in capitals");
    assert_eq!((is_drawn(&mut window, "File"), is_drawn(&mut window, "FILE")), (true, false));
}
