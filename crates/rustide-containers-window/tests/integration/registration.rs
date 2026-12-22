//! Tests of [`register_containers_window`]: what it adds to the application.

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::CommandId;
use rustide_containers_window::register_containers_window;
use rustide_user_interface::{CommandDispatcher, DockingService};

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
