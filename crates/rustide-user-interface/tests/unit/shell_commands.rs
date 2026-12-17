//! Unit tests for the shell's commands and menus.

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{CommandAvailability, MenuItem};
use rustide_workspace::HostLaunchOptions;

use crate::{CommandDispatcher, DocumentWell, SolutionService, main_menus, register_shell_commands};

#[test]
fn main_menus_when_called_should_list_the_thirteen_menus_in_order() {
    // Act
    let menus = main_menus();

    // Assert
    let labels: Vec<&str> = menus.iter().map(|menu| menu.label).collect();
    assert_eq!(labels, ["File", "Edit", "View", "Git", "Project", "Build", "Debug", "Test", "Analyze", "Tools", "Extensions", "Window", "Help"]);
}

#[test]
fn register_shell_commands_when_called_should_resolve_every_file_menu_row() {
    // Arrange
    let context = TestAppContext::single();
    let solution = context.update(|app| app.new(|_| SolutionService::new(HostLaunchOptions::from_environment())));

    // Act
    let result = context.update(|app| {
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents)
    });

    // Assert
    assert_eq!(result, Ok(()));
    let file = main_menus().into_iter().next().map_or_else(Vec::new, |menu| menu.items);
    let ids = MenuItem::command_ids(&file);
    assert!(ids.len() > 10);
    let availability: Vec<Option<CommandAvailability>> =
        context.read(|app| ids.iter().map(|id| CommandDispatcher::command(app, *id).map(|command| command.availability)).collect());
    assert!(availability.iter().all(Option::is_some), "unresolved: {availability:?}");
    assert!(availability.contains(&Some(CommandAvailability::Available)));
}

#[test]
fn register_shell_commands_when_called_twice_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    let solution = context.update(|app| app.new(|_| SolutionService::new(HostLaunchOptions::from_environment())));
    context
        .update(|app| {
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents)
        })
        .expect("the first registration succeeds");

    // Act
    let result = context.update(|app| {
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents)
    });

    // Assert
    assert!(result.is_err());
}
