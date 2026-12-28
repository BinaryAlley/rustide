//! The commands of the Error List that need no window (ERRORLIST-061).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_workspace::{EntrySources, ErrorListEntryId};

use crate::{
    CommandDispatcher, CommandHandler, DocumentWell, ErrorColumn, ErrorListService, ListScope, SelectionChange, SettingsRegistry, SortDirection,
    error_list_service::{SHOW_ERRORS, SHOW_MESSAGES, SHOW_WARNINGS},
    message_place::open_at_place,
};

/// Selects an entry of the Error List: a click on it (ERRORLIST-025).
pub const SELECT_ENTRY: CommandId = CommandId::new("error-list.select-entry");
/// Selects all entries shown: Ctrl+A in the list, and Edit > Select All while it is in use (ERRORLIST-025).
pub const SELECT_ALL_ENTRIES: CommandId = CommandId::new("error-list.select-all");
/// Selects an entry and opens its file at its place: a double-click on it (ERRORLIST-026).
pub const OPEN_ENTRY: CommandId = CommandId::new("error-list.open-entry");
/// Shows or hides the errors (ERRORLIST-010).
pub const TOGGLE_ERRORS: CommandId = CommandId::new("error-list.toggle-errors");
/// Shows or hides the warnings (ERRORLIST-010).
pub const TOGGLE_WARNINGS: CommandId = CommandId::new("error-list.toggle-warnings");
/// Shows or hides the messages (ERRORLIST-010).
pub const TOGGLE_MESSAGES: CommandId = CommandId::new("error-list.toggle-messages");
/// Chooses whose entries are shown: the Source box (DIAG-055).
pub const SELECT_ENTRY_SOURCES: CommandId = CommandId::new("error-list.select-source");
/// Chooses the files whose entries are shown: the Scope box (ERRORLIST-019).
pub const SET_ERROR_SCOPE: CommandId = CommandId::new("error-list.set-scope");
/// Shows only the entries with a text: the search box (ERRORLIST-022).
pub const SEARCH_ERRORS: CommandId = CommandId::new("error-list.search");
/// Empties the search box: Esc in the window (ERRORLIST-022).
pub const CLEAR_ERROR_SEARCH: CommandId = CommandId::new("error-list.clear-search");
/// Takes back everything that narrows the list (ERRORLIST-020).
pub const CLEAR_ERROR_FILTERS: CommandId = CommandId::new("error-list.clear-all-filters");
/// Sorts the entries by a column: a click on its heading (ERRORLIST-016).
pub const SORT_ERRORS: CommandId = CommandId::new("error-list.sort");
/// What the command that sorts calls no direction, which gives back the order of the list.
pub const UNSORTED_ERRORS: &str = "none";
/// The key context of the Error List's window, where the shortcuts for its entries work.
pub const ERROR_LIST_KEY_CONTEXT: &str = "ErrorList";

/// The input of the command that opens an entry.
const ENTRY_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "entry",
    description: "The id of an entry, as the state error-list.entries lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The inputs of the command that selects an entry.
const SELECT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "entry",
        description: "The id of an entry, as the state error-list.entries lists it.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "selection",
        description: "What becomes of the other entries: only unselects them, toggle keeps them and turns the entry itself around, range selects from the entry selected last in another way up to this one and nothing else. It is only when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that chooses whose entries are shown.
const SOURCES_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "name",
    description: "Whose entries are shown: Build + Live Analysis, Build Only or Live Analysis Only.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the command that chooses the scope.
const SCOPE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "scope",
    description: "The entries that are shown: entire-solution, current-project (those of the project of the active document or of the item selected in Solution Explorer, whichever was used last), current-document, changed-documents (those of the open documents with unsaved changes) or open-documents.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the command that searches.
const SEARCH_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "The text that the shown entries have in one of the columns shown, whatever its capitals. With an empty one all are shown.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The inputs of the command that sorts.
const SORT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "column",
        description: "The id of the column that the entries are sorted by, as the state error-list.window lists the columns.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "direction",
        description: "up for the beginning of the alphabet, the smallest number or the errors first, down for the other end first, or none to no longer sort by the column.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "isAdded",
        description: "true to keep the columns that the entries are sorted by already, before this one, as a click with Shift held does. It is false when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Registers the commands of the Error List and the settings behind its severity buttons. Entries are opened in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or settings is already registered.
pub(crate) fn register_error_list_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let select: CommandHandler = Rc::new(|arguments, handler_app| ErrorListService::select(handler_app, entry_id(arguments)?, selection_change(arguments)?));
    CommandDispatcher::register(app, Command::new(SELECT_ENTRY, "Select Entry").with_parameters(SELECT_PARAMETERS), Some(select))?;
    let select_all: CommandHandler = Rc::new(|_, handler_app| {
        ErrorListService::select_all(handler_app);
        Ok(())
    });
    let select_all_command = Command::new(SELECT_ALL_ENTRIES, "Select All").with_shortcut("Ctrl+A").with_shortcut_context(ERROR_LIST_KEY_CONTEXT);
    CommandDispatcher::register(app, select_all_command, Some(select_all))?;
    let place_documents = documents.clone();
    let open: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = entry_id(arguments)?;
        ErrorListService::select(handler_app, id, SelectionChange::Only)?;
        match ErrorListService::place_of(handler_app, id) {
            Some(place) => open_at_place(&place_documents, &place.path, place.start.map(|position| position..position), handler_app),
            None => Ok(()),
        }
    });
    CommandDispatcher::register(app, Command::new(OPEN_ENTRY, "Open Entry").with_parameters(ENTRY_PARAMETERS), Some(open))?;
    let select_sources: CommandHandler = Rc::new(|arguments, handler_app| {
        let name = arguments.get("name").unwrap_or_default();
        let sources =
            EntrySources::from_name(name).ok_or_else(|| format!("name must be {}, not \"{name}\"", EntrySources::ALL.map(EntrySources::name).join(", ")))?;
        ErrorListService::show_sources(handler_app, sources);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SELECT_ENTRY_SOURCES, "Source").with_parameters(SOURCES_PARAMETERS), Some(select_sources))?;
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
    ErrorListService::follow_documents(app, documents);
    register_view_commands(app)
}

/// Registers the commands that decide which entries are shown (ERRORLIST-019, ERRORLIST-020, ERRORLIST-022).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is already registered.
fn register_view_commands(app: &mut App) -> Result<(), CommandError> {
    let set_scope: CommandHandler = Rc::new(|arguments, handler_app| {
        ErrorListService::set_scope(handler_app, ListScope::from_argument(arguments.get("scope").unwrap_or_default())?);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SET_ERROR_SCOPE, "Scope").with_parameters(SCOPE_PARAMETERS), Some(set_scope))?;
    let search: CommandHandler = Rc::new(|arguments, handler_app| {
        ErrorListService::set_search(handler_app, arguments.get("text").unwrap_or_default());
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SEARCH_ERRORS, "Search Error List").with_parameters(SEARCH_PARAMETERS), Some(search))?;
    let clear_search: CommandHandler = Rc::new(|_, handler_app| {
        ErrorListService::set_search(handler_app, "");
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CLEAR_ERROR_SEARCH, "Clear Search of Error List"), Some(clear_search))?;
    let clear: CommandHandler = Rc::new(|_, handler_app| {
        ErrorListService::clear_filters(handler_app);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CLEAR_ERROR_FILTERS, "Clear All Filters").with_icon("clear-all-filters"), Some(clear))?;
    let sort: CommandHandler = Rc::new(|arguments, handler_app| {
        let column = ErrorColumn::from_argument(arguments.get("column").unwrap_or_default())?;
        let direction = sort_direction(arguments.get("direction").unwrap_or_default())?;
        ErrorListService::sort(handler_app, column, direction, flag(arguments, "isAdded")?.unwrap_or(false));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SORT_ERRORS, "Sort Error List").with_parameters(SORT_PARAMETERS), Some(sort))?;
    let service = ErrorListService::global(app);
    CommandDispatcher::set_enablement(app, CLEAR_ERROR_FILTERS, Rc::new(move |enabled_app| service.read(enabled_app).has_filters_to_clear(enabled_app)));
    Ok(())
}

/// Returns the direction that `name` is, or `None` for no longer sorting.
fn sort_direction(name: &str) -> Result<Option<SortDirection>, String> {
    if name == UNSORTED_ERRORS {
        return Ok(None);
    }
    SortDirection::from_name(name).map(Some).ok_or_else(|| format!("direction must be up, down or none, not \"{name}\""))
}

/// Returns what the argument `name` answers, or `None` when it is left out.
fn flag(arguments: &CommandArguments, name: &str) -> Result<Option<bool>, String> {
    arguments.get(name).map(|text| text.parse().map_err(|_| format!("{name} must be true or false, not \"{text}\""))).transpose()
}

/// Returns the id in the argument `entry`.
fn entry_id(arguments: &CommandArguments) -> Result<ErrorListEntryId, String> {
    let text = arguments.get("entry").unwrap_or_default();
    text.parse().map(ErrorListEntryId::new).map_err(|_| format!("entry must be the id of an entry, not \"{text}\""))
}

/// Returns what the argument `selection` says becomes of the other entries: they are unselected when it is left out.
fn selection_change(arguments: &CommandArguments) -> Result<SelectionChange, String> {
    let Some(text) = arguments.get("selection") else { return Ok(SelectionChange::Only) };
    SelectionChange::from_name(text).ok_or_else(|| format!("selection must be only, toggle or range, not \"{text}\""))
}
