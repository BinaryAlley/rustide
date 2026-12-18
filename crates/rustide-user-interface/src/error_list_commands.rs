//! The commands of the Error List that need no window (ERRORLIST-061).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_workspace::ErrorListEntryId;

use crate::{
    CommandDispatcher, CommandHandler, DocumentWell, ErrorListService, SettingsRegistry,
    error_list_service::{SHOW_ERRORS, SHOW_MESSAGES, SHOW_WARNINGS},
    message_place::open_at_place,
};

/// Selects an entry of the Error List: a click on it (ERRORLIST-025).
pub const SELECT_ENTRY: CommandId = CommandId::new("error-list.select-entry");
/// Selects an entry and opens its file at its place: a double-click on it (ERRORLIST-026).
pub const OPEN_ENTRY: CommandId = CommandId::new("error-list.open-entry");
/// Shows or hides the errors (ERRORLIST-010).
pub const TOGGLE_ERRORS: CommandId = CommandId::new("error-list.toggle-errors");
/// Shows or hides the warnings (ERRORLIST-010).
pub const TOGGLE_WARNINGS: CommandId = CommandId::new("error-list.toggle-warnings");
/// Shows or hides the messages (ERRORLIST-010).
pub const TOGGLE_MESSAGES: CommandId = CommandId::new("error-list.toggle-messages");

/// The input of the commands for one entry.
const ENTRY_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "entry",
    description: "The id of an entry, as the state error-list.entries lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Registers the commands of the Error List and the settings behind its severity buttons. Entries are opened in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or settings is already registered.
pub(crate) fn register_error_list_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let select: CommandHandler = Rc::new(|arguments, handler_app| ErrorListService::select(handler_app, entry_id(arguments)?));
    CommandDispatcher::register(app, Command::new(SELECT_ENTRY, "Select Entry").with_parameters(ENTRY_PARAMETERS), Some(select))?;
    let place_documents = documents.clone();
    let open: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = entry_id(arguments)?;
        ErrorListService::select(handler_app, id)?;
        match ErrorListService::place_of(handler_app, id) {
            Some(place) => open_at_place(&place_documents, &place.path, place.start, handler_app),
            None => Ok(()),
        }
    });
    CommandDispatcher::register(app, Command::new(OPEN_ENTRY, "Open Entry").with_parameters(ENTRY_PARAMETERS), Some(open))?;
    for (id, label, setting) in
        [(TOGGLE_ERRORS, "Show Errors", SHOW_ERRORS), (TOGGLE_WARNINGS, "Show Warnings", SHOW_WARNINGS), (TOGGLE_MESSAGES, "Show Messages", SHOW_MESSAGES)]
    {
        SettingsRegistry::register(app, &setting).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
        let toggle: CommandHandler = Rc::new(move |_, handler_app| {
            let is_shown = SettingsRegistry::get(handler_app, &setting);
            SettingsRegistry::set(handler_app, &setting, !is_shown);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(id, label), Some(toggle))?;
    }
    Ok(())
}

/// Returns the id in the argument `entry`.
fn entry_id(arguments: &CommandArguments) -> Result<ErrorListEntryId, String> {
    let text = arguments.get("entry").unwrap_or_default();
    text.parse().map(ErrorListEntryId::new).map_err(|_| format!("entry must be the id of an entry, not \"{text}\""))
}
