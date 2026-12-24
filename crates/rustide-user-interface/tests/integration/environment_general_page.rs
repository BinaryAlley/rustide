//! Integration tests for the page Environment > General of the options window (OPTENV-017 to OPTENV-023).

use rustide_commands::CommandOutcome;
use rustide_user_interface::{GroupPlace, OptionsEntry, register_environment_general_page, register_options_entry};
use serde_json::{Value, json};

use crate::{
    global_shell::GlobalShell,
    options_shell::{find, flattened},
};

/// The id of the page.
const PAGE: &str = "environment.general";

/// The settings of the page that do something, as the settings file names them: the number of recent items, the title case of the menu bar, what the close
/// button closes, the colors of the tooltips, and the number of documents in the Window menu.
const SETTINGS: [&str; 5] = [
    "environment.recent-item-count",
    "environment.title-case-menu-bar",
    "docking.close-button-affects-active-tool-window-only",
    "environment.tooltip-colors",
    "environment.window-menu-item-count",
];

/// The rows of the group Visual Experience from top to bottom: the label, the kind of control, whether it does something, and whether it needs a restart.
const VISUAL_EXPERIENCE: [(&str, &str, bool, bool); 10] = [
    ("Color Theme:", "choice", false, false),
    ("Tooltip colors:", "choice", true, false),
    ("Separate font settings from color theme selection", "check-box", false, false),
    ("Use the system's high contrast settings", "check-box", false, true),
    ("Apply title case styling to menu bar", "check-box", true, false),
    ("Use compact menu and search bar", "check-box", false, true),
    ("Optimize rendering for screens with different pixel densities", "check-box", false, true),
    ("Automatically adjust visual experience based on client performance", "check-box", false, false),
    ("Enable rich client visual experience", "check-box", false, false),
    ("Use hardware graphics acceleration if available", "check-box", false, false),
];

/// The rows below the group, in the same way.
const BELOW_THE_GROUP: [(&str, &str, bool, bool); 6] = [
    ("Items to show in Window menu:", "number", true, false),
    ("Items to show in recently used files list:", "number", true, false),
    ("Show status bar", "check-box", false, true),
    ("Close button affects active tool window only", "check-box", true, false),
    ("Auto Hide button affects active tool window only", "check-box", false, false),
    ("On startup, open:", "choice", false, false),
];

/// Returns the shell with the section Environment in its options window, as the application announces it, and no page in it.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_the_section() -> Result<GlobalShell, String> {
    let shell = GlobalShell::new(&[])?;
    let section = OptionsEntry { id: "environment", name: "Environment", parent: None, place: Some(GroupPlace::new(200)), search_words: &[] };
    shell.context.update(|app| register_options_entry(app, section)).map_err(|error| error.to_string())?;
    Ok(shell)
}

/// Returns the shell with the page in its options window.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_the_page() -> Result<GlobalShell, String> {
    let shell = shell_with_the_section()?;
    shell.context.update(register_environment_general_page).map_err(|error| error.to_string())?;
    Ok(shell)
}

/// Returns what the row `row` of a page says about itself, in the shape of [`VISUAL_EXPERIENCE`].
fn told(row: &Value) -> (String, String, bool, bool) {
    let text = |field: &str| row.get(field).and_then(Value::as_str).unwrap_or_default().to_owned();
    let flag = |field: &str| row.get(field).and_then(Value::as_bool).unwrap_or_default();
    (text("label"), text("kind"), flag("isImplemented"), flag("requiresRestart"))
}

/// Returns what `options.settings` says about the setting `name`.
fn listed(shell: &GlobalShell, name: &str) -> Value {
    find(&shell.state("options.settings"), "name", name)
}

/// Covers OPTENV-017, OPTENV-018 and OPTENV-019: the page holds the rows of the spec in their order, the group first, with nothing about an assistant or
/// an outside service, and says of each row whether it does something. It is there once.
#[test]
fn register_environment_general_page_when_called_should_put_the_rows_of_the_spec_on_the_page() {
    // Arrange
    let shell = shell_with_the_section().expect("the shell can be set up");

    // Act
    let results = shell.context.update(|app| [register_environment_general_page(app), register_environment_general_page(app)]);
    let opened = shell.run("tools.options", &[("page", PAGE)]);

    // Assert
    assert!(matches!(results, [Ok(()), Err(_)]), "{results:?}");
    assert_eq!(opened, CommandOutcome::Completed);
    let contents = shell.state_at("options.window", "/contents");
    let group = contents.get(0).cloned().unwrap_or_default();
    let in_the_group: Vec<_> = group.get("items").and_then(Value::as_array).into_iter().flatten().map(told).collect();
    let below: Vec<_> = contents.as_array().into_iter().flatten().skip(1).map(told).collect();
    let expected = |rows: &[(&str, &str, bool, bool)]| -> Vec<_> {
        rows.iter().map(|(label, kind, is_implemented, needs_restart)| ((*label).to_owned(), (*kind).to_owned(), *is_implemented, *needs_restart)).collect()
    };
    assert_eq!((group.get("kind"), group.get("heading")), (Some(&json!("group")), Some(&json!("Visual Experience"))));
    assert_eq!(in_the_group, expected(&VISUAL_EXPERIENCE));
    assert_eq!(below, expected(&BELOW_THE_GROUP));
    let red_with_a_value: Vec<Value> =
        flattened(&contents).into_iter().filter(|row| row.get("isImplemented") == Some(&json!(false)) && row.get("value") != Some(&Value::Null)).collect();
    assert_eq!(red_with_a_value, Vec::<Value>::new(), "a row that is not implemented shows no value");
}

/// Covers OPTENV-020 to OPTENV-023, OPTENV-026, OPTIONS-081 and OPTIONS-083: each setting of the page is listed with the page, its label, its default and what
/// it allows, and agents may change every one of them.
#[test]
fn options_settings_when_read_should_list_the_settings_of_the_page_with_what_they_allow() {
    // Arrange
    let shell = shell_with_the_page().expect("the shell can be set up");
    let expected = [
        ("Items to show in recently used files list:", json!(10), json!({ "kind": "number", "minimum": 1, "maximum": 24 })),
        ("Apply title case styling to menu bar", json!(true), json!({ "kind": "boolean" })),
        ("Close button affects active tool window only", json!(true), json!({ "kind": "boolean" })),
        ("Tooltip colors:", json!("light"), json!({ "kind": "choice", "values": ["light", "dark"] })),
        ("Items to show in Window menu:", json!(10), json!({ "kind": "number", "minimum": 1, "maximum": 24 })),
    ];

    for (name, (label, default, allowed)) in SETTINGS.into_iter().zip(expected) {
        // Act
        let setting = listed(&shell, name);

        // Assert
        let read = |field: &str| setting.get(field).cloned().unwrap_or_default();
        assert_eq!(
            [read("page"), read("label"), read("default"), read("value"), read("allowed")],
            [json!(PAGE), json!(label), default.clone(), default, allowed]
        );
        assert_eq!((read("isForUserOnly"), read("requiresRestart")), (json!(false), json!(false)), "{name}");
    }
}

/// Covers OPTENV-020 to OPTENV-023, OPTENV-026 and OPTIONS-050: what the user chooses on the page is in force after OK, all of it, and the list of tooltip
/// colors names its two values.
#[test]
fn accept_when_the_settings_of_the_page_were_changed_should_put_them_in_force() {
    // Arrange
    let shell = shell_with_the_page().expect("the shell can be set up");
    shell.run("tools.options", &[("page", PAGE)]);
    let colors = find(&Value::Array(flattened(&shell.state_at("options.window", "/contents"))), "setting", SETTINGS[3]);
    let titles =
        || -> Vec<Value> { shell.state("shell.menus").as_array().into_iter().flatten().map(|menu| menu.get("title").cloned().unwrap_or_default()).collect() };
    let titles_before = titles();

    // Act
    let outcomes: Vec<CommandOutcome> = SETTINGS
        .into_iter()
        .zip(["3", "false", "false", "dark", "4"])
        .map(|(name, value)| shell.run("options.set-value", &[("setting", name), ("value", value)]))
        .collect();
    let before_ok = SETTINGS.map(|name| listed(&shell, name).get("value").cloned().unwrap_or_default());
    let accepted = shell.run("options.accept", &[]);

    // Assert
    assert_eq!(colors.get("choices"), Some(&json!([{ "value": "light", "name": "Light" }, { "value": "dark", "name": "Dark" }])));
    assert!(outcomes.iter().all(|outcome| *outcome == CommandOutcome::Completed) && accepted == CommandOutcome::Completed, "{outcomes:?}, {accepted:?}");
    assert_eq!(before_ok, [json!(10), json!(true), json!(true), json!("light"), json!(10)], "OPTIONS-052");
    assert_eq!(
        SETTINGS.map(|name| listed(&shell, name).get("value").cloned().unwrap_or_default()),
        [json!(3), json!(false), json!(false), json!("dark"), json!(4)]
    );
    let in_capitals: Vec<Value> = titles_before.iter().map(|title| json!(title.as_str().unwrap_or_default().to_uppercase())).collect();
    assert!(!titles_before.is_empty() && titles() == in_capitals, "the menu strip follows at once: {:?}", titles());
}

/// Covers OPTENV-020 and OPTIONS-054: a number of recent items outside 1 to 24 is wrong input, which OK does not save.
#[test]
fn accept_when_the_number_of_recent_items_is_outside_its_limits_should_save_nothing() {
    for typed in ["0", "25", "ten"] {
        // Arrange
        let shell = shell_with_the_page().expect("the shell can be set up");
        shell.run("tools.options", &[("page", PAGE)]);

        // Act
        shell.run("options.set-value", &[("setting", SETTINGS[0]), ("value", typed)]);
        let refused = shell.run("options.accept", &[]);

        // Assert
        let shown = find(&Value::Array(flattened(&shell.state_at("options.window", "/contents"))), "setting", SETTINGS[0]);
        assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("1 to 24")), "{typed}: {refused:?}");
        assert_eq!((shown.get("value"), shown.get("message")), (Some(&json!(typed)), Some(&json!("Enter a whole number from 1 to 24."))), "{typed}");
        assert_eq!(listed(&shell, SETTINGS[0]).get("value"), Some(&json!(10)), "{typed}");
    }
}
