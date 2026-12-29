//! The navigation history's commands (NAVHIST-030 to NAVHIST-033, NAVHIST-040) and the `shell.navigation-history`
//! state (NAVHIST-041).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{
    CommandDispatcher, CommandHandler, DocumentWell, StateRegistry,
    navigation_service::{HistoryDirection, NavigationService},
};

/// View > Navigate Backward (Ctrl+-): goes to the previous place (NAVHIST-030).
pub const NAVIGATE_BACKWARD: CommandId = CommandId::new("view.navigate-backward");
/// View > Navigate Forward (Ctrl+Shift+-): goes to the next place (NAVHIST-031).
pub const NAVIGATE_FORWARD: CommandId = CommandId::new("view.navigate-forward");
/// Opens the history list, or closes it when it is open: Navigate Backward's drop-down part (NAVHIST-005, NAVHIST-010).
pub const NAVIGATION_HISTORY_LIST: CommandId = CommandId::new("view.navigation-history-list");
/// Closes the history list without going anywhere: Esc or a click outside it (NAVHIST-013).
pub const CLOSE_NAVIGATION_HISTORY_LIST: CommandId = CommandId::new("view.close-navigation-history-list");
/// Goes to a row of the history list: a click on the row (NAVHIST-013, NAVHIST-040).
pub const CHOOSE_FROM_NAVIGATION_HISTORY: CommandId = CommandId::new("view.choose-from-navigation-history");

/// Edit > Go To > Go To Last Edit Location (NAVHIST-043).
const GO_TO_LAST_EDIT_LOCATION: CommandId = CommandId::new("edit.go-to-last-edit-location");

/// The input of the command that goes to a row of the history list.
const ROW_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "row",
    description: "The row of the history list to go to, counted from 0 at the top, as the state shell.navigation-history lists its rows.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Creates the navigation service over `documents`, and registers its commands and the `shell.navigation-history`
/// state. Navigate Backward and the list are enabled while there is a place to go back to, and Navigate Forward while
/// there is one to go forward to (NAVHIST-003, NAVHIST-033).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or the state is already registered.
pub(crate) fn register_navigation_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let service = NavigationService::create(app, documents);
    for (id, label, shortcut, icon, direction) in [
        (NAVIGATE_BACKWARD, "Navigate Backward", "Ctrl+-", "navigate-backward", HistoryDirection::Backward),
        (NAVIGATE_FORWARD, "Navigate Forward", "Ctrl+Shift+-", "navigate-forward", HistoryDirection::Forward),
    ] {
        let navigating = service.clone();
        let navigate: CommandHandler = Rc::new(move |_, handler_app| NavigationService::navigate(&navigating, direction, handler_app));
        CommandDispatcher::register(app, Command::new(id, label).with_shortcut(shortcut).with_icon(icon), Some(navigate))?;
        let enabled = service.clone();
        let can_go = move |enabled_app: &App| {
            let history = enabled.read(enabled_app).history();
            match direction {
                HistoryDirection::Backward => history.can_navigate_backward(),
                HistoryDirection::Forward => history.can_navigate_forward(),
            }
        };
        CommandDispatcher::set_enablement(app, id, Rc::new(can_go));
    }
    let list_service = service.clone();
    let list: CommandHandler = Rc::new(move |_, handler_app| {
        list_service.update(handler_app, NavigationService::toggle_list);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(NAVIGATION_HISTORY_LIST, "Navigation History List"), Some(list))?;
    let list_enabled = service.clone();
    CommandDispatcher::set_enablement(
        app,
        NAVIGATION_HISTORY_LIST,
        Rc::new(move |enabled_app| list_enabled.read(enabled_app).history().can_navigate_backward()),
    );
    let close_service = service.clone();
    let close: CommandHandler = Rc::new(move |_, handler_app| {
        close_service.update(handler_app, NavigationService::close_list);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CLOSE_NAVIGATION_HISTORY_LIST, "Close Navigation History List"), Some(close))?;
    register_last_edit(app, &service)?;
    let choose_service = service.clone();
    let choose: CommandHandler = Rc::new(move |arguments, handler_app| {
        let text = arguments.get("row").unwrap_or_default();
        let row = text.parse::<usize>().map_err(|_| format!("row must be a whole number from 0, not {text}"))?;
        NavigationService::choose(&choose_service, row, handler_app)
    });
    CommandDispatcher::register(
        app,
        Command::new(CHOOSE_FROM_NAVIGATION_HISTORY, "Choose from Navigation History").with_parameters(ROW_PARAMETERS),
        Some(choose),
    )?;
    StateRegistry::register(
        app,
        "shell.navigation-history",
        "The navigation history: its places as the history list shows them, newest first, each with its document and position or its tool window and selected item, its row text and whether it is the current place, and withheld, the reason, where the line of a document is not told; whether Navigate Backward and Navigate Forward can go anywhere; whether the list is open; and lastEdit, the path and the line of the last edit, or null.",
        Rc::new(move |reader_app| service.read(reader_app).to_json(reader_app)),
    )
    .map_err(|_| CommandError::DuplicateId { id: CommandId::new("shell.navigation-history") })
}

/// Registers Go To Last Edit Location, which is disabled without an edit (NAVHIST-043, NAVHIST-044).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
fn register_last_edit(app: &mut App, service: &Entity<NavigationService>) -> Result<(), CommandError> {
    let (going, enabled) = (service.clone(), service.clone());
    let go: CommandHandler = Rc::new(move |_, handler_app| NavigationService::go_to_last_edit(&going, handler_app));
    let command = Command::new(GO_TO_LAST_EDIT_LOCATION, "Go To Last Edit Location").with_shortcut("Ctrl+Shift+Bkspce");
    CommandDispatcher::register(app, command, Some(go))?;
    CommandDispatcher::set_enablement(app, GO_TO_LAST_EDIT_LOCATION, Rc::new(move |enabled_app| enabled.read(enabled_app).has_last_edit()));
    Ok(())
}
