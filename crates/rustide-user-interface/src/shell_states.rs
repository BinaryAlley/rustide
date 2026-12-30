//! The shell's own states: what the status bar says, what the menus and the main toolbar hold, which solution is open, and what the outputs and the Error
//! List hold.

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{MenuCommandRow, MenuItem};
use rustide_workspace::ProjectState;
use serde_json::{Value, json};

use crate::{
    CommandDispatcher, DebugService, ErrorListService, OutputService, RecentSolutions, SolutionService, StateRegistry, TaskbarButton,
    menu_group::{menus_with_groups, visible_rows},
    status_bar::status_bar_state,
    toolbar_group::{second_row_with_groups, toolbar_with_groups},
    toolbar_state,
};

/// Registers the shell's states, reading the open solution from `solution`.
///
/// # Errors
///
/// Returns the identifier of a state that is already registered.
pub fn register_shell_states(app: &mut App, solution: &Entity<SolutionService>) -> Result<(), &'static str> {
    StateRegistry::register(
        app,
        "shell.status-bar",
        "The text of the status bar at the bottom of the main window, with the command that a click on it runs when it has one; what stands in front of the text, such as the number of matches of Quick Find, while there is something, and then the text is not drawn when it only says that Rustide is ready; and, while there are any, its items from left to right. Each has the side it stands at and what it shows of this: its id, its text, its tooltip, its progress as how many of a total are completed, and a warning dot on its icon; when a click on it runs a command, also that command and whether it is implemented and enabled. An item that the window is too narrow for is marked as left out.",
        Rc::new(status_bar_state),
    )?;
    StateRegistry::register(
        app,
        "shell.menus",
        "The menus of the menu strip, each with its label, its title as the strip draws it, whether it is implemented, and the label, shortcut and state of every row.",
        Rc::new(|reader_app| {
            Value::Array(
                menus_with_groups(reader_app)
                    .iter()
                    .map(|menu| {
                        json!({
                            "label": menu.label,
                            "title": menu.title(reader_app).to_string(),
                            "isImplemented": CommandDispatcher::is_menu_implemented(reader_app, &menu.items),
                            "rows": menu_rows_state(&menu.items, reader_app),
                        })
                    })
                    .collect(),
            )
        }),
    )?;
    StateRegistry::register(
        app,
        "shell.toolbar",
        "The main window's toolbar row: its buttons and separators in order, each button with its command, its tooltip and whether its command is implemented and enabled; a button whose drop-down part opens a menu also with that part's command, whether the menu is open and its rows.",
        Rc::new(|reader_app| toolbar_state(&toolbar_with_groups(reader_app), reader_app)),
    )?;
    StateRegistry::register(
        app,
        "shell.second-toolbar",
        "The second row of the main window's toolbar, in the form of shell.toolbar; empty while there is no such row. During a debugging session it has the boxes with the current program, its thread and its call, and buttons for threads. The call is left out for an AI agent that may not use its file, and the name of the thread for one that may not read what programs write.",
        Rc::new(|reader_app| toolbar_state(&second_row_with_groups(reader_app), reader_app)),
    )?;
    TaskbarButton::register_state(app)?;
    RecentSolutions::register_state(app)?;
    OutputService::register_state(app)?;
    ErrorListService::register_state(app)?;
    DebugService::register_state(app)?;
    let solution = solution.clone();
    StateRegistry::register(
        app,
        "workspace.solution",
        "The open solution: its file, its folder, whether it is still loading, and the load state of each project; null when none is open.",
        Rc::new(move |reader_app| solution_state(solution.read(reader_app))),
    )
}

/// Returns the rows that a menu of `items` lists now ([`CommandDispatcher::set_visibility`]) as state: each row's kind, command, label, shortcut, whether it is
/// enabled, for command and submenu rows whether it is implemented (NOTDONE-006), and for one that can have a check mark whether it has it. A row that only
/// informs has nothing but its kind and its label (SENEST-006).
pub fn menu_rows_state(items: &[MenuItem], app: &App) -> Value {
    rows_state(&visible_rows(items.to_vec(), app), false, app)
}

/// Returns `items`, all of which are listed, in a submenu when `is_in_submenu`, as state.
fn rows_state(items: &[MenuItem], is_in_submenu: bool, app: &App) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| match item {
                MenuItem::Command(id) | MenuItem::DisabledCommand(id) => {
                    let command = CommandDispatcher::command(app, *id);
                    let label = if is_in_submenu { CommandDispatcher::label_in_submenu(app, *id) } else { CommandDispatcher::label(app, *id) };
                    json!({
                        "kind": "command",
                        "command": id.as_str(),
                        "label": label.as_ref(),
                        "shortcut": command.as_ref().and_then(|command| command.shortcut),
                        "isEnabled": matches!(item, MenuItem::Command(_)) && CommandDispatcher::is_enabled(app, *id),
                        "isImplemented": CommandDispatcher::is_menu_item_implemented(app, item),
                    })
                }
                MenuItem::CommandRow(row) => command_row_state(row, is_in_submenu, app),
                MenuItem::Submenu { label, items: submenu_items } => json!({
                    "kind": "submenu",
                    "label": label,
                    "isImplemented": CommandDispatcher::is_menu_item_implemented(app, item),
                    "rows": rows_state(submenu_items, true, app),
                }),
                MenuItem::EmptySubmenu { label } => json!({ "kind": "submenu", "label": label, "isEnabled": false, "isImplemented": true, "rows": [] }),
                MenuItem::Separator => json!({ "kind": "separator" }),
            })
            .collect(),
    )
}

/// Returns `row`, a row of a submenu when `is_in_submenu`, as state. Only a row that can have a check mark says whether it has it.
fn command_row_state(row: &MenuCommandRow, is_in_submenu: bool, app: &App) -> Value {
    let label = row.shown_label().map_or_else(
        || if is_in_submenu { CommandDispatcher::label_in_submenu(app, row.command) } else { CommandDispatcher::label(app, row.command) },
        |label| label.to_owned().into(),
    );
    if row.is_information {
        return json!({ "kind": "information", "label": label.as_ref() });
    }
    let mut state = json!({
        "kind": "command",
        "command": row.command.as_str(),
        "label": label.as_ref(),
        "shortcut": CommandDispatcher::command(app, row.command).and_then(|command| command.shortcut).filter(|_| row.shows_shortcut),
        "isEnabled": row.is_available && CommandDispatcher::is_enabled(app, row.command),
        "isImplemented": CommandDispatcher::is_implemented(app, row.command),
    });
    if let (Some(is_checked), Some(fields)) = (row.is_checked, state.as_object_mut()) {
        fields.insert("isChecked".to_owned(), is_checked.into());
    }
    if let (Some(tooltip), Some(fields)) = (&row.tooltip, state.as_object_mut()) {
        fields.insert("tooltip".to_owned(), tooltip.as_str().into());
    }
    if let (false, Some(fields)) = (row.children.is_empty(), state.as_object_mut()) {
        fields.insert("rows".to_owned(), rows_state(&row.children, true, app));
    }
    state
}

/// Returns the state of the open solution, or null when none is open.
fn solution_state(service: &SolutionService) -> Value {
    let Some(session) = service.session() else { return Value::Null };
    let solution = session.solution();
    let projects: Vec<Value> = solution
        .project_paths()
        .iter()
        .map(|path| {
            let (state, message) = match session.project_state(path) {
                Some(ProjectState::Loaded(_)) => ("loaded", None),
                Some(ProjectState::Failed { message } | ProjectState::Outdated { message, .. }) => ("failed", Some(message.clone())),
                Some(ProjectState::Unloaded) => ("unloaded", None),
                Some(ProjectState::Loading) | None => ("loading", None),
            };
            json!({ "path": path.display().to_string(), "state": state, "message": message })
        })
        .collect();
    json!({
        "path": solution.path().display().to_string(),
        "folder": solution.folder().display().to_string(),
        "name": solution.name(),
        "isLoading": service.is_loading(),
        "projects": projects,
    })
}

#[cfg(test)]
#[path = "../tests/unit/shell_states.rs"]
mod tests;
