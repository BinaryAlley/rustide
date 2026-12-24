//! Tests of [`register_containers_window`]: what it adds to the application.

use std::path::Path;

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_containers_window::{
    CONTAINERS_WINDOW, ContainerEngineClient, EngineLimits, container_engine_clients, register_containers_window, use_container_engine_clients,
};
use rustide_user_interface::{CommandDispatcher, DockingService};
use serde_json::Value;

use crate::containers_shell::ContainersShell;

#[test]
fn register_containers_window_when_called_should_register_the_command_of_every_control() {
    // Arrange
    let shell = ContainersShell::new().expect("the shell can be set up");
    let expected = [
        "view.containers",
        "containers.show-containers",
        "containers.show-images",
        "containers.show-environment",
        "containers.show-labels",
        "containers.show-ports",
        "containers.show-volumes",
        "containers.show-files",
        "containers.show-logs",
        "containers.show-details",
        "containers.show-layers",
        "containers.refresh",
        "containers.select-container",
        "containers.select-image",
        "containers.select-group",
        "containers.toggle-group",
        "containers.collapse-all",
        "containers.start",
        "containers.stop",
        "containers.remove",
        "containers.prune",
        "containers.remove-image",
        "containers.prune-images",
        "containers.copy-full-tag",
        "containers.show-all-containers",
        "containers.show-only-solution-containers",
        "containers.refresh-logs",
        "containers.clear-logs",
        "containers.toggle-log-stream",
        "containers.open-terminal",
        "containers.attach-to-process",
        "containers.run-image",
        "containers.run-image-interactive",
        "containers.pull-image",
        "containers.tag-image",
        "containers.move-column",
        "containers.set-column-width",
    ];

    // Act
    let registered: Vec<&'static str> = shell.context.read(|app| CommandDispatcher::commands(app).into_iter().map(|command| command.id.as_str()).collect());

    // Assert
    for id in expected {
        assert!(registered.contains(&id), "{id} is not registered");
    }
    let own: Vec<&&str> = registered.iter().filter(|id| id.starts_with("containers.")).collect();
    assert_eq!(own.len(), expected.len() - 1, "the feature has commands that this test does not know: {own:?}");
}

#[test]
fn register_containers_window_when_called_twice_should_fail_the_second_time() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let (first, second) = context.update(|app| {
        let docking = app.new(|_| DockingService::new(0.25));
        (register_containers_window(app, &docking), register_containers_window(app, &docking))
    });

    // Assert
    assert_eq!(first, Ok(()));
    assert!(second.is_err(), "{second:?}");
    assert!(context.read(|app| CommandDispatcher::command(app, CommandId::new("containers.refresh")).is_some()));
}

/// Covers CONTAINERS-130: the glyph of every command of the window is one of our own drawings.
#[test]
fn register_containers_window_when_called_should_give_its_commands_only_icons_we_drew() {
    // Arrange
    let shell = ContainersShell::new().expect("the shell can be set up");
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");

    // Act
    let icons: Vec<(&'static str, &'static str)> = shell.context.read(|app| {
        let own = CommandDispatcher::commands(app)
            .into_iter()
            .filter(|command| command.id.as_str() == "view.containers" || command.id.as_str().starts_with("containers."));
        own.filter_map(|command| command.icon.map(|icon| (command.id.as_str(), icon))).collect()
    });

    // Assert
    let missing: Vec<&(&str, &str)> = icons.iter().filter(|(_, icon)| !sources.join(format!("{icon}.pcraft")).is_file()).collect();
    assert_eq!(missing, Vec::<&(&str, &str)>::new());
    assert!(icons.iter().any(|(id, _)| *id == "view.containers"), "the window has a glyph: {icons:?}");
}

/// Covers CONTAINERS-002: the window is closed until its command shows it, also when nothing else stands below the documents.
#[test]
fn register_containers_window_when_called_should_leave_the_window_closed_until_its_command_shows_it() {
    // Arrange
    let context = TestAppContext::single();
    let docking = context.update(|app| app.new(|_| DockingService::new(0.25)));
    let is_shown = || context.read(|app| docking.read(app).is_shown(CONTAINERS_WINDOW));

    // Act
    let registered = context.update(|app| register_containers_window(app, &docking));
    let at_first = is_shown();
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new("view.containers"), &CommandArguments::default(), app));

    // Assert
    assert_eq!(registered, Ok(()));
    assert!(!at_first, "nothing opens the window by itself");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(is_shown(), "its command shows it");
}

/// Covers CONTAINERS-001: the command that shows the window, with its label and its shortcut, and its row in View > Other Windows.
#[test]
fn register_containers_window_when_called_should_put_the_row_of_the_window_into_view_other_windows() {
    // Arrange
    let shell = ContainersShell::new().expect("the shell can be set up");
    let rows_below = |rows: &Value, label: &str| -> Value {
        let row = rows.as_array().into_iter().flatten().find(|row| row["label"] == label);
        row.map_or(Value::Null, |found| found["rows"].clone())
    };

    // Act
    let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new("view.containers")));
    let menus = shell.state("shell.menus");

    // Assert
    let registered = command.expect("the command is registered");
    assert_eq!((registered.label, registered.shortcut), ("Containers", Some("Ctrl+K, Ctrl+O")));
    let other_windows = rows_below(&rows_below(&menus, "View"), "Other Windows");
    let has_row = other_windows.as_array().into_iter().flatten().any(|row| row["command"] == "view.containers");
    assert!(has_row, "View > Other Windows: {other_windows}");
}

/// Covers CONTAINERS-011 and CONTAINERS-115: until the application names the clients there is none, so that nothing starts a program by itself; afterwards
/// the clients are those that it named, in their order.
#[test]
fn container_engine_clients_when_the_application_names_them_should_be_those_and_none_before() {
    // Arrange
    let context = TestAppContext::single();
    let named = vec![ContainerEngineClient::new("first-sample-client"), ContainerEngineClient::new("second-sample-client")];

    // Act
    let before = context.read(container_engine_clients);
    context.update(|app| use_container_engine_clients(app, named.clone(), EngineLimits::default()));
    let after = context.read(container_engine_clients);

    // Assert
    assert_eq!(before, Vec::new());
    assert_eq!(after, named);
}

/// Covers CONTAINERS-011: the shell of these tests reads from its fake client and from no other program.
#[test]
fn container_engine_clients_when_read_in_the_shell_of_the_tests_should_be_the_fake_client_alone() {
    // Arrange
    let shell = ContainersShell::new().expect("the shell can be set up");

    // Act
    let clients = shell.context.read(container_engine_clients);

    // Assert
    assert_eq!(clients, [shell.engine.client()]);
}
