//! Tests of the settings of the Containers window (CONTAINERS-090 to CONTAINERS-092) and of their page of the options window.

use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::containers_shell::{ContainersShell, WINDOW_STATE};

/// The setting that names the rows of containers.
const DISPLAY_STRING_FORMAT: &str = "containers.display-string-format";

/// The setting that groups the containers by their Compose project.
const GROUP_BY_COMPOSE_PROJECT: &str = "containers.group-by-compose-project";

/// Returns the setting that names the rows of containers, as the options window sets it.
const fn format_setting() -> Setting<Value> {
    Setting { name: DISPLAY_STRING_FORMAT, default: Value::Null, description: "" }
}

/// Covers CONTAINERS-091 and CONTAINERS-092: a display format names the rows with its four names replaced and everything else kept, at once and without
/// asking the engine again, and an empty one or one of spaces names them as before.
#[test]
fn display_string_format_when_changed_should_name_the_rows_anew_without_reading_again() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let calls_before = shell.calls_of("").len();

    // Act
    shell.set_setting(DISPLAY_STRING_FORMAT, json!("{ContainerName} [{ContainerID}] {ImageName} <{ProjectName}> {Other}"));
    let formatted = shell.row_texts();
    shell.set_setting(DISPLAY_STRING_FORMAT, json!("   "));
    let of_spaces = shell.row_texts();

    // Assert
    let expected = [
        "shop",
        "  shop-database [bbbbbbbbbbbb] sample/database:15 <shop> {Other}",
        "  web-shop [aaaaaaaaaaaa] sample/web-shop:1.0 <shop> {Other}",
        "Other Containers",
        "  builder [cccccccccccc] sample/build-tools:latest <> {Other}",
    ];
    assert_eq!(formatted, expected);
    assert_eq!(of_spaces[1], "  sample/database:15 (shop-database)");
    assert_eq!(shell.calls_of("").len(), calls_before, "a setting asks the engine nothing");
}

/// Covers CONTAINERS-021, CONTAINERS-090 and CONTAINERS-092: while the containers are not grouped by their Compose project, all stand in the group of the
/// other containers.
#[test]
fn group_by_compose_project_when_switched_off_should_put_every_container_into_one_group() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    shell.select_container("web-shop");

    // Act
    shell.set_setting(GROUP_BY_COMPOSE_PROJECT, json!(false));
    let ungrouped = shell.row_texts();
    let selected = shell.state(WINDOW_STATE)["selected"]["name"].clone();
    shell.set_setting(GROUP_BY_COMPOSE_PROJECT, json!(true));

    // Assert
    let expected = ["Other Containers", "  sample/build-tools:latest (builder)", "  sample/database:15 (shop-database)", "  sample/web-shop:1.0 (web-shop)"];
    assert_eq!(ungrouped, expected);
    assert_eq!(selected, json!("web-shop"));
    assert_eq!(shell.row_texts().first().map(String::as_str), Some("shop"));
}

/// Covers CONTAINERS-090: every setting is registered with the default of the spec, and agents read of each who may change it.
#[test]
fn settings_when_registered_should_have_the_defaults_of_the_spec() {
    // Arrange
    let shell = ContainersShell::new().expect("the shell can be set up");
    let expected = [
        "containers.confirm-before-pruning-containers",
        "containers.confirm-before-pruning-images",
        "containers.confirm-before-removing-a-container",
        "containers.confirm-before-removing-an-image",
        DISPLAY_STRING_FORMAT,
        GROUP_BY_COMPOSE_PROJECT,
    ];

    // Act
    let registered: Vec<&'static str> = shell.context.read(|app| SettingsRegistry::settings(app).into_iter().map(|(name, _)| name).collect());
    let settings = shell.state("options.settings");

    // Assert
    let described = |name: &str| -> Value {
        let found = settings.as_array().and_then(|all| all.iter().find(|setting| setting["name"] == name));
        found.map_or(Value::Null, |setting| json!([setting["default"], setting["page"], setting["label"], setting["isForUserOnly"]]))
    };
    let page = "container-tools.containers-window";
    for name in expected {
        assert!(registered.contains(&name), "{name} is not registered");
    }
    assert_eq!(described(expected[0]), json!([true, page, "Confirm before pruning containers", true]));
    assert_eq!(described(expected[1]), json!([true, page, "Confirm before pruning images", true]));
    assert_eq!(described(expected[2]), json!([true, page, "Confirm before removing a container", true]));
    assert_eq!(described(expected[3]), json!([true, page, "Confirm before removing an image", true]));
    assert_eq!(described(GROUP_BY_COMPOSE_PROJECT), json!([true, page, "Group containers by the Compose project", false]));
    // The format has no control yet, so no page says that agents may change it: it has no page and is for the user only until then.
    assert_eq!(described(DISPLAY_STRING_FORMAT), json!(["", null, null, true]));
}

/// Covers CONTAINERS-015 and CONTAINERS-092: a change of a setting returns before the rows are made anew, which happens in the background, and of several
/// changes that follow at once the last one counts.
#[test]
fn settings_when_changed_should_make_the_rows_in_the_background_as_the_last_change_says() {
    // Arrange
    let shell = ContainersShell::with_samples().expect("the shell can be set up");
    shell.show();
    let before = shell.row_texts();

    // Act
    shell.context.update(|app| SettingsRegistry::set(app, &format_setting(), json!("first {ContainerName}")));
    let at_once = shell.row_texts();
    shell.context.update(|app| SettingsRegistry::set(app, &format_setting(), json!("second {ContainerName}")));
    shell.context.run_until_parked();

    // Assert
    assert_eq!(at_once, before, "the rows were made while the setting was changed");
    assert_eq!(shell.row_texts(), ["shop", "  second shop-database", "  second web-shop", "Other Containers", "  second builder"]);
}
