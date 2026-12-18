//! Unit tests for the shell's commands and menus.

use std::rc::Rc;

use gpui::{App, AppContext as _, TestAppContext};
use rustide_commands::{Command, CommandAvailability, CommandError, CommandId, MenuItem};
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

/// Registers the shell's commands in `app`, with no solution and no document open.
fn register_shell(app: &mut App) -> Result<(), CommandError> {
    let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
    let documents = app.new(|_| DocumentWell::new());
    register_shell_commands(app, &solution, &documents)
}

/// Registers the commands `ids` as a feature that implements them does.
fn register_feature(app: &mut App, ids: &[CommandId]) -> Result<(), CommandError> {
    ids.iter().try_for_each(|id| CommandDispatcher::register(app, Command::new(*id, "Brought by a feature"), Some(Rc::new(|_, _| Ok(())))))
}

/// Covers NOTDONE-005 and AGENTS.md rule 60: every command the shell lists for a feature that does not exist yet is a placeholder, whether the feature
/// registers after the shell or before it.
#[test]
fn register_shell_commands_when_a_feature_brings_the_commands_listed_as_not_implemented_should_give_way_to_it() {
    // Arrange
    let shell_only = TestAppContext::single();
    shell_only.update(register_shell).expect("the commands are new");
    let listed: Vec<CommandId> = shell_only.read(|app| {
        let commands = CommandDispatcher::commands(app);
        commands.into_iter().map(|command| command.id).filter(|id| !CommandDispatcher::is_implemented(app, *id)).collect()
    });

    for is_feature_first in [false, true] {
        let context = TestAppContext::single();

        // Act
        let result = context.update(|app| {
            if is_feature_first {
                register_feature(app, &listed)?;
                return register_shell(app);
            }
            register_shell(app)?;
            register_feature(app, &listed)
        });

        // Assert
        assert_eq!(result, Ok(()), "feature first: {is_feature_first}");
        let left: Vec<CommandId> = context.read(|app| listed.iter().copied().filter(|id| !CommandDispatcher::is_implemented(app, *id)).collect());
        assert_eq!(left, Vec::<CommandId>::new(), "feature first: {is_feature_first}");
    }
    for id in ["view.git-changes", "view.git-repository", "view.error-list", "view.output", "view.test-explorer", "file.new-project", "window.search"] {
        assert!(listed.contains(&CommandId::new(id)), "{id} is listed: {listed:?}");
    }
}

/// Covers AGENTS.md rule 60: without any feature, every row the shell lists still has its label, also the one of Solution Explorer (MENUBAR-027), which is
/// itself a feature that can be left out. The Edit menu has its own tests.
#[test]
fn register_shell_commands_when_no_feature_is_registered_should_resolve_every_row_of_the_file_and_view_menus() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let result = context.update(register_shell);

    // Assert
    assert_eq!(result, Ok(()));
    let rows: Vec<MenuItem> = main_menus().into_iter().filter(|menu| ["File", "View"].contains(&menu.label)).flat_map(|menu| menu.items).collect();
    let ids = MenuItem::command_ids(&rows);
    let unresolved: Vec<CommandId> = context.read(|app| ids.into_iter().filter(|id| CommandDispatcher::command(app, *id).is_none()).collect());
    assert_eq!(unresolved, Vec::<CommandId>::new());
    let solution_explorer = context.read(|app| CommandDispatcher::command(app, CommandId::new("view.solution-explorer"))).expect("the row is resolved");
    assert_eq!((solution_explorer.label, solution_explorer.shortcut), ("Solution Explorer", Some("Ctrl+W, S")));
    assert_eq!(solution_explorer.availability, CommandAvailability::NotImplemented);
}
