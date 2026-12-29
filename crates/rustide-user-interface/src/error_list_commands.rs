//! The commands of the Error List that need no window (ERRORLIST-061).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_workspace::{EntrySources, ErrorListEntryId};

use crate::{
    CommandDispatcher, CommandHandler, DocumentWell, ErrorColumn, ErrorListService, ListScope, ListUsedLast, RUN_PROGRAMS, SelectionChange, SettingsRegistry,
    SortDirection, StatusMessage, WebPages,
    error_grouping::ERROR_GROUPING_SETTING,
    error_list_service::{NOTHING_SELECTED, SHOW_ERRORS, SHOW_MESSAGES, SHOW_WARNINGS},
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
/// Shows or hides the entries with a value in a column: the list below its heading (ERRORLIST-020).
pub const SET_ERROR_COLUMN_FILTER: CommandId = CommandId::new("error-list.set-column-filter");
/// Puts the entries in groups by a column: the context menu (ERRORLIST-021).
pub const GROUP_ERRORS: CommandId = CommandId::new("error-list.group-by");
/// Collapses or expands a group: a double-click on its row (ERRORLIST-021).
pub const TOGGLE_ERROR_GROUP: CommandId = CommandId::new("error-list.toggle-group");
/// Sorts the entries by a column: a click on its heading (ERRORLIST-016).
pub const SORT_ERRORS: CommandId = CommandId::new("error-list.sort");
/// What the command that sorts calls no direction, which gives back the order of the list.
pub const UNSORTED_ERRORS: &str = "none";
/// Copies the selected entries (ERRORLIST-045).
pub const COPY_ENTRIES: CommandId = CommandId::new("error-list.copy");
/// Copies one entry with all its fields (ERRORLIST-045).
pub const COPY_ENTRY_ROW: CommandId = CommandId::new("error-list.copy-row");
/// Opens the documentation page of a code: a click on it (ERRORLIST-030).
pub const SHOW_ENTRY_HELP: CommandId = CommandId::new("error-list.show-help");
/// Shows or hides the details of an entry: a click on the triangle before its glyph (ERRORLIST-029).
pub const TOGGLE_ENTRY_DETAILS: CommandId = CommandId::new("error-list.toggle-details");
/// Goes to the next entry (ERRORLIST-027).
pub const NEXT_ENTRY: CommandId = CommandId::new("error-list.next-entry");
/// Goes to the previous entry (ERRORLIST-027).
pub const PREVIOUS_ENTRY: CommandId = CommandId::new("error-list.previous-entry");
/// Does what [`NEXT_ENTRY`] does, with a key that it shares with the lists of other features (OUTPUT-055).
const NEXT_LOCATION: CommandId = CommandId::new("error-list.next-location");
/// Does what [`PREVIOUS_ENTRY`] does, with a key that it shares with the lists of other features (OUTPUT-055).
const PREVIOUS_LOCATION: CommandId = CommandId::new("error-list.previous-location");
/// What the entries are called among the lists whose places F8 goes through (OUTPUT-055).
const ERRORS: &str = "error-list";
/// The key context of the Error List's window, where the shortcuts for its entries work.
pub const ERROR_LIST_KEY_CONTEXT: &str = "ErrorList";

/// The input of the command that opens an entry.
const ENTRY_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "entry",
    description: "The id of an entry, as the state error-list.entries lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the commands that act on the entry selected last unless another one is named.
const OPTIONAL_ENTRY_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "entry",
    description: "The id of an entry, as the state error-list.entries lists it. It is the one selected last when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The inputs of the command that selects an entry.
const SELECT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "entry",
        description: "The id of an entry, as the state error-list.entries lists it. Either this or group is given.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "group",
        description: "The group whose row is selected in place of an entry, as the groups in the state error-list.window are called.",
        kind: ParameterKind::Text,
        is_required: false,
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

/// The inputs of the command that filters by a column.
const COLUMN_FILTER_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "column",
        description: "The column whose values are meant: code, project, file or tool.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "value",
        description: "The value whose entries are meant, as the entries have it, which can be empty. All values that there are now are meant when it is left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "isShown", description: "Whether these entries are shown: true or false.", kind: ParameterKind::Text, is_required: true },
];

/// The input of the command that groups.
const GROUPING_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column that the entries are grouped by: severity, code, project, path, file or source. The one that they are grouped by already ends the groups.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the command that collapses or expands a group.
const GROUP_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "group",
    description: "The group, as the groups in the state error-list.window are called.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The inputs of the command that sorts.
const SORT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "column",
        description: "The id of the column that the entries are sorted by, shown or not: severity, code, description, project, path, file, line, column, source or tool.",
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
    let select: CommandHandler = Rc::new(|arguments, handler_app| {
        ListUsedLast::use_list(handler_app, ERRORS);
        let change = selection_change(arguments)?;
        match arguments.get("group").filter(|_| arguments.get("entry").is_none()) {
            Some(group) => ErrorListService::select_group(handler_app, group, change),
            None => ErrorListService::select(handler_app, entry_id(arguments)?, change),
        }
    });
    CommandDispatcher::register(app, Command::new(SELECT_ENTRY, "Select Entry").with_parameters(SELECT_PARAMETERS), Some(select))?;
    let select_all: CommandHandler = Rc::new(|_, handler_app| {
        ErrorListService::select_all(handler_app);
        Ok(())
    });
    let select_all_command = Command::new(SELECT_ALL_ENTRIES, "Select All").with_shortcut("Ctrl+A").with_shortcut_context(ERROR_LIST_KEY_CONTEXT);
    CommandDispatcher::register(app, select_all_command, Some(select_all))?;
    let place_documents = documents.clone();
    let open: CommandHandler = Rc::new(move |arguments, handler_app| open_entry(&place_documents, entry_id(arguments)?, handler_app));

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
    register_entry_commands(app, documents)?;
    register_view_commands(app)
}

/// Selects the entry `id` and opens its file at its place, if it has one (ERRORLIST-026).
fn open_entry(documents: &Entity<DocumentWell>, id: ErrorListEntryId, app: &mut App) -> Result<(), String> {
    ListUsedLast::use_list(app, ERRORS);
    ErrorListService::select(app, id, SelectionChange::Only)?;
    match ErrorListService::place_of(app, id) {
        Some(place) => open_at_place(documents, &place.path, place.start.map(|position| position..position), app),
        None => Ok(()),
    }
}

/// Goes to the entry after the one selected last, or before it unless `is_forward`. At the end the status bar says that there is none (ERRORLIST-027).
fn go_beside(documents: &Entity<DocumentWell>, is_forward: bool, app: &mut App) -> Result<(), String> {
    if let Some(id) = ErrorListService::entry_beside(app, is_forward) {
        return open_entry(documents, id, app);
    }
    let direction = if is_forward { "after" } else { "before" };
    StatusMessage::set(app, format!("The Error List shows no entry with a place {direction} this one."));
    Ok(())
}

/// Registers the commands that go from entry to entry, copy entries, show their details and open the page about a code (ERRORLIST-027, ERRORLIST-029,
/// ERRORLIST-030, ERRORLIST-045).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is already registered.
fn register_entry_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    // The keys of the last two mean something else in a comparison and in other views, which come first unless the list has the focus.
    let shared = |command: Command| command.with_preferred_context(ERROR_LIST_KEY_CONTEXT);
    for (command, is_forward) in [
        (Command::new(NEXT_ENTRY, "Next Error").with_shortcut("Ctrl+Shift+F12"), true),
        (Command::new(PREVIOUS_ENTRY, "Previous Error"), false),
        (shared(Command::new(NEXT_LOCATION, "Next Location in Error List").with_shortcut("F8")), true),
        (shared(Command::new(PREVIOUS_LOCATION, "Previous Location in Error List").with_shortcut("Shift+F8")), false),
    ] {
        let opened_in = documents.clone();
        CommandDispatcher::register(app, command, Some(Rc::new(move |_, handler_app| go_beside(&opened_in, is_forward, handler_app))))?;
    }
    ListUsedLast::share_keys(app, ERRORS, [NEXT_LOCATION, PREVIOUS_LOCATION]);
    // Until another list is used the keys are for this one.
    ListUsedLast::use_list(app, ERRORS);
    let in_the_list = |command: Command| command.with_shortcut_context(ERROR_LIST_KEY_CONTEXT);
    let copy_command = in_the_list(Command::new(COPY_ENTRIES, "Copy").with_shortcut("Ctrl+C").with_icon("copy"));
    CommandDispatcher::register(app, copy_command, Some(Rc::new(|_, handler_app| ErrorListService::copy_selected(handler_app))))?;
    CommandDispatcher::set_enablement(app, COPY_ENTRIES, Rc::new(ErrorListService::has_selected));
    let copy_row_command = in_the_list(Command::new(COPY_ENTRY_ROW, "Copy Row").with_shortcut("Ctrl+Shift+C")).with_parameters(OPTIONAL_ENTRY_PARAMETERS);
    let copy_row: CommandHandler = Rc::new(|arguments, handler_app| ErrorListService::copy_row(handler_app, entry_or_current(arguments, handler_app)?));
    CommandDispatcher::register(app, copy_row_command, Some(copy_row))?;
    let details: CommandHandler = Rc::new(|arguments, handler_app| {
        let id = entry_or_current(arguments, handler_app)?;
        ErrorListService::toggle_details(handler_app, id)
    });
    let details_command = Command::new(TOGGLE_ENTRY_DETAILS, "Show or Hide Details of Error").with_parameters(OPTIONAL_ENTRY_PARAMETERS);
    CommandDispatcher::register(app, details_command, Some(details))?;
    register_help_command(app)
}

/// Registers the command that opens the page about a code (ERRORLIST-030).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
fn register_help_command(app: &mut App) -> Result<(), CommandError> {
    let in_the_list = |command: Command| command.with_shortcut_context(ERROR_LIST_KEY_CONTEXT);
    // Only this one starts another program (ERRORLIST-063).
    let help_command = in_the_list(Command::new(SHOW_ENTRY_HELP, "Show Error Help").with_shortcut("F1"))
        .with_parameters(OPTIONAL_ENTRY_PARAMETERS)
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
    let show_help: CommandHandler = Rc::new(|arguments, handler_app| {
        let address = ErrorListService::help_address_of(handler_app, entry_or_current(arguments, handler_app)?)?;
        let opening = WebPages::open(handler_app, &address)?;
        handler_app
            .spawn(async move |task_app| {
                if let Err(error) = opening.await {
                    task_app.update(|update_app| StatusMessage::set(update_app, format!("The page cannot be opened: {error}.")));
                }
            })
            .detach();
        Ok(())
    });
    CommandDispatcher::register(app, help_command, Some(show_help))
}

/// Returns the entry that the argument `entry` names, or the one selected last when it is left out.
fn entry_or_current(arguments: &CommandArguments, app: &App) -> Result<ErrorListEntryId, String> {
    if arguments.get("entry").is_some() {
        return entry_id(arguments);
    }
    ErrorListService::current_entry(app).ok_or_else(|| NOTHING_SELECTED.to_owned())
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
    let filter: CommandHandler = Rc::new(|arguments, handler_app| {
        let column = ErrorColumn::from_argument(arguments.get("column").unwrap_or_default())?;
        if !ErrorColumn::FILTERED.contains(&column) {
            return Err(format!("The column \"{}\" has no filter.", column.id()));
        }
        let is_shown = flag(arguments, "isShown")?.ok_or_else(|| "The argument isShown is missing.".to_owned())?;
        ErrorListService::set_column_filter(handler_app, column, arguments.get("value").map(str::to_owned), is_shown)
    });
    let filter_command = Command::new(SET_ERROR_COLUMN_FILTER, "Filter Error List by Column").with_parameters(COLUMN_FILTER_PARAMETERS);
    CommandDispatcher::register(app, filter_command, Some(filter))?;
    let sort: CommandHandler = Rc::new(|arguments, handler_app| {
        let column = ErrorColumn::from_argument(arguments.get("column").unwrap_or_default())?;
        let direction = sort_direction(arguments.get("direction").unwrap_or_default())?;
        ErrorListService::sort(handler_app, column, direction, flag(arguments, "isAdded")?.unwrap_or(false));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SORT_ERRORS, "Sort Error List").with_parameters(SORT_PARAMETERS), Some(sort))?;
    SettingsRegistry::register(app, &ERROR_GROUPING_SETTING).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    let group: CommandHandler = Rc::new(|arguments, handler_app| {
        let grouping = SettingsRegistry::get(handler_app, &ERROR_GROUPING_SETTING).toggled(arguments.get("column").unwrap_or_default())?;
        SettingsRegistry::set(handler_app, &ERROR_GROUPING_SETTING, grouping);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(GROUP_ERRORS, "Group Error List").with_parameters(GROUPING_PARAMETERS), Some(group))?;
    let toggle_group: CommandHandler = Rc::new(|arguments, handler_app| {
        ErrorListService::toggle_group(handler_app, arguments.get("group").ok_or_else(|| "The argument group is missing.".to_owned())?)
    });
    let toggle_command = Command::new(TOGGLE_ERROR_GROUP, "Collapse or Expand Group of Errors").with_parameters(GROUP_PARAMETERS);
    CommandDispatcher::register(app, toggle_command, Some(toggle_group))?;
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
