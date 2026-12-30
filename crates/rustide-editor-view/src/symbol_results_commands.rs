//! The commands of the Find Symbol Results window (GODEF-014, GODEF-016, FINDREF-013 to FINDREF-021). They act on the window that was used last.

use std::rc::Rc;

use gpui::{App, ClipboardItem, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, DocumentFocus, FileAccess, ListUsedLast, SelectionChange, Setting, SettingsRegistry, SortDirection, StatusMessage,
    ToolWindowCommandEnablement, copy_to_clipboard, go_to_name, main_document_well, register_column_commands,
};
use serde::{Serialize, de::DeserializeOwned};

use crate::{
    reference_list::{close_reference_list, list_references_of},
    symbol_result_grouping::{IMPLEMENTATIONS_GROUPING, REFERENCES_GROUPING, SymbolResultGrouping},
    symbol_result_scope::SymbolResultScope,
    symbol_results::{RowDestination, SearchedRelation, SymbolResults},
    symbol_results_columns::{ARRANGED_COLUMNS, COLUMNS, COLUMNS_SETTING},
    symbol_results_rows::SymbolResultKey,
    symbol_results_state::ToldResults,
    symbol_results_windows::{RESULTS_LIST, SymbolResultsWindows, not_available, show_window_with_number},
};

/// Opens the place of a row of the results window (GODEF-014).
pub(crate) const OPEN_RESULT: CommandId = CommandId::new("symbol-results.open");
/// Collapses or expands a group of the results window (GODEF-014).
pub(crate) const TOGGLE_GROUP: CommandId = CommandId::new("symbol-results.toggle-group");
/// Selects a row of the results window (GODEF-014).
pub(crate) const SELECT_RESULT: CommandId = CommandId::new("symbol-results.select");
/// The scope box: which places are shown (FINDREF-017).
pub(crate) const SCOPE: CommandId = CommandId::new("symbol-results.scope");
/// Copies the selected results (FINDREF-017).
pub(crate) const COPY: CommandId = CommandId::new("symbol-results.copy");
/// Goes to the previous result (FINDREF-015).
pub(crate) const PREVIOUS_LOCATION: CommandId = CommandId::new("symbol-results.previous-location");
/// Goes to the next result (FINDREF-015).
pub(crate) const NEXT_LOCATION: CommandId = CommandId::new("symbol-results.next-location");
/// Shows all places again (FINDREF-017).
pub(crate) const CLEAR_ALL_FILTERS: CommandId = CommandId::new("symbol-results.clear-all-filters");
/// Makes the next search use another window, or not any more (FINDREF-018).
pub(crate) const KEEP_RESULTS: CommandId = CommandId::new("symbol-results.keep-results");
/// Shows the results as plain text, or in columns again (FINDREF-017).
pub(crate) const LIST_VIEW: CommandId = CommandId::new("symbol-results.list-view");
/// The box Group by (FINDREF-017).
pub(crate) const GROUP_BY: CommandId = CommandId::new("symbol-results.group-by");
/// The placeholder of the choices of that box that are not implemented yet: those with paths and with containing types and members (FINDREF-017).
pub(crate) const GROUP_BY_OTHER_PARTS: CommandId = CommandId::new("symbol-results.group-by-other-parts");
/// The search box: shows only the results with a text (FINDREF-019).
pub(crate) const SEARCH: CommandId = CommandId::new("symbol-results.search");
/// Ends the search under way (FINDREF-005).
pub(crate) const STOP_SEARCH: CommandId = CommandId::new("symbol-results.stop-search");
/// Shows one of the windows with results, on which the commands act then (FINDREF-018).
pub(crate) const SHOW_WINDOW: CommandId = CommandId::new("symbol-results.show-window");
/// Context menu: shows or hides a column (FINDREF-020).
pub(crate) const TOGGLE_COLUMN: CommandId = CommandId::new("symbol-results.toggle-column");
/// Context menu: Lock column widths (FINDREF-020).
pub(crate) const LOCK_COLUMN_WIDTHS: CommandId = CommandId::new("symbol-results.lock-column-widths");

/// Collapses every group (REFHINT-050).
pub(crate) const COLLAPSE_ALL: CommandId = CommandId::new("symbol-results.collapse-all");
/// Searches the uses of a listed declaration again (REFHINT-060).
pub(crate) const REFRESH: CommandId = CommandId::new("symbol-results.refresh");

/// The key context of the list of results, where the shortcuts for its rows work.
pub(crate) const RESULTS_KEY_CONTEXT: &str = "SymbolResults";

/// The input of [`OPEN_RESULT`].
const OPEN_RESULT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "row",
    description: "The 0-based position of a place among the locations the state symbol-results.window lists, or the state reference-list while the list of a reference hint is open; the row that was selected last when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`TOGGLE_GROUP`].
const TOGGLE_GROUP_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "project",
    description: "The id of a group the state symbol-results.window lists: the name of a project, or for a definition such as Orchard.App > definition 3, or the path of a file in a list by file.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SELECT_RESULT`].
const SELECT_RESULT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "row",
        description: "The 0-based position of a place among the locations the state symbol-results.window lists.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "group", description: "The id of a group, to select its heading.", kind: ParameterKind::Text, is_required: false },
    CommandParameter {
        name: "selection",
        description: "How the row is selected: only, toggle or range. Only when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`SCOPE`].
const SCOPE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "scope",
    description: "The files whose places are shown: entire-solution, current-project, current-document, changed-documents (the open ones with unsaved changes) or open-documents.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`GROUP_BY`].
const GROUPING_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "grouping",
    description: "The groups that the results stand in: project-then-definition, definition-only, definition-then-project, no-grouping or project-only. Implementations have no-grouping and project-only.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SEARCH`].
const TEXT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "The text that the shown results have in one of their columns, whatever its capitals. With an empty one all are shown.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SHOW_WINDOW`].
const WINDOW_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "window",
    description: "The number of the window with results, as the state symbol-results.windows lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`TOGGLE_COLUMN`].
const COLUMN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column that is hidden if it is shown, and shown if it is hidden: code, file, line, col, project, kind or path.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Registers the commands of the results window and its settings.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when a command or setting is already registered.
pub(crate) fn register_symbol_results_commands(app: &mut App) -> Result<(), CommandError> {
    register_setting(app, &COLUMNS_SETTING)?;
    register_setting(app, &REFERENCES_GROUPING)?;
    register_setting(app, &IMPLEMENTATIONS_GROUPING)?;
    register_row_commands(app)?;
    register_filter_commands(app)?;
    register_look_commands(app)?;
    register_list_commands(app)?;
    let keep: CommandHandler = Rc::new(|_, run_app| windows(run_app)?.update(run_app, |this, context| this.toggle_kept(context)));
    CommandDispatcher::register(app, Command::new(KEEP_RESULTS, "Keep Results").with_icon("status-padlock"), Some(keep))?;
    enable_while(app, KEEP_RESULTS, SymbolResultsWindows::can_toggle_kept);
    let show: CommandHandler = Rc::new(|arguments, run_app| show_window_with_number(run_app, required(arguments, "window")?));
    CommandDispatcher::register(app, Command::new(SHOW_WINDOW, "Show Symbol Results").with_parameters(WINDOW_PARAMETERS), Some(show))?;
    let stop = changing(|results, _, context| {
        results.stop_search(context);
        Ok(())
    });
    let stop_command = Command::new(STOP_SEARCH, "Stop Finding References").with_shortcut("Esc").with_shortcut_context(RESULTS_KEY_CONTEXT);
    CommandDispatcher::register(app, stop_command, Some(stop))?;
    enable_while(app, STOP_SEARCH, |_, results, _| results.is_searching());
    Ok(())
}

/// Registers the commands at the lower edge of a list by file (REFHINT-050, REFHINT-052).
fn register_list_commands(app: &mut App) -> Result<(), CommandError> {
    let collapse = changing(|results, _, context| {
        results.collapse_all(context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(COLLAPSE_ALL, "Collapse All"), Some(collapse))?;
    enable_while(app, COLLAPSE_ALL, |_, results, _| results.has_groups());
    let refresh: CommandHandler = Rc::new(|_, run_app| {
        let set = acted_on(run_app)?;
        let results = set.read(run_app);
        let listed = results.listed_now().ok_or_else(|| "Only a list of the references of a declaration can be refreshed.".to_owned())?;
        let folded = results.collapsed_ids();
        list_references_of(&set, listed, folded, run_app)
    });
    CommandDispatcher::register(app, Command::new(REFRESH, "Refresh"), Some(refresh))?;
    enable_while(app, REFRESH, |_, results, _| results.is_by_file());
    Ok(())
}

/// Registers `setting`.
fn register_setting<Value: Clone + PartialEq + Serialize + DeserializeOwned + 'static>(app: &mut App, setting: &Setting<Value>) -> Result<(), CommandError> {
    SettingsRegistry::register(app, setting).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}

/// Registers the commands that select rows and go to them.
fn register_row_commands(app: &mut App) -> Result<(), CommandError> {
    let open: CommandHandler = Rc::new(open_result);
    CommandDispatcher::register(app, Command::new(OPEN_RESULT, "Open Symbol Result").with_parameters(OPEN_RESULT_PARAMETERS), Some(open))?;
    let toggle: CommandHandler = Rc::new(toggle_group);
    CommandDispatcher::register(app, Command::new(TOGGLE_GROUP, "Toggle Symbol Result Group").with_parameters(TOGGLE_GROUP_PARAMETERS), Some(toggle))?;
    let select: CommandHandler = Rc::new(select_result);
    CommandDispatcher::register(app, Command::new(SELECT_RESULT, "Select Symbol Result").with_parameters(SELECT_RESULT_PARAMETERS), Some(select))?;
    let steps = [
        (PREVIOUS_LOCATION, "Previous Location", "Shift+F8", "previous-message", SortDirection::Up),
        (NEXT_LOCATION, "Next Location", "F8", "next-message", SortDirection::Down),
    ];
    for (id, label, shortcut, icon, direction) in steps {
        let step: CommandHandler = Rc::new(move |_, run_app| go_to_next(direction, run_app));
        CommandDispatcher::register(app, Command::new(id, label).with_shortcut(shortcut).with_icon(icon), Some(step))?;
        enable_while(app, id, |_, results, _| results.is_open && results.has_places_shown());
        ListUsedLast::share_keys(app, RESULTS_LIST, [id]);
    }
    let copy: CommandHandler = Rc::new(|_, run_app| {
        let text = acted_on(run_app)?.read(run_app).text_to_copy(&FileAccess::now(run_app))?;
        copy_to_clipboard(ClipboardItem::new_string(text), run_app);
        Ok(())
    });
    let copy_command = Command::new(COPY, "Copy").with_shortcut("Ctrl+C").with_shortcut_context(RESULTS_KEY_CONTEXT).with_icon("copy");
    CommandDispatcher::register(app, copy_command, Some(copy))?;
    enable_while(app, COPY, |_, results, _| results.has_selected_result());
    Ok(())
}

/// Registers the commands that decide which places are shown (FINDREF-017, FINDREF-019).
fn register_filter_commands(app: &mut App) -> Result<(), CommandError> {
    let scope = changing(|results, arguments, context| {
        check_has_toolbar(results)?;
        let name = required(arguments, "scope")?;
        results.set_scope(SymbolResultScope::from_name(name).ok_or_else(|| format!("There is no scope called \"{name}\"."))?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SCOPE, "Scope of the Results").with_parameters(SCOPE_PARAMETERS), Some(scope))?;
    let search = changing(|results, arguments, context| {
        check_has_toolbar(results)?;
        results.set_text(required(arguments, "text")?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SEARCH, "Search Find All References").with_parameters(TEXT_PARAMETERS), Some(search))?;
    let clear = changing(|results, _, context| {
        results.clear_filters(context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CLEAR_ALL_FILTERS, "Clear All Filters").with_icon("clear-all-filters"), Some(clear))?;
    enable_while(app, CLEAR_ALL_FILTERS, |_, results, _| results.has_filters());
    Ok(())
}

/// Registers the commands that decide how the places are shown: grouped, as text, and in which columns (FINDREF-017, FINDREF-020). The list view has neither
/// groups nor columns.
fn register_look_commands(app: &mut App) -> Result<(), CommandError> {
    let list_view = changing(|results, _, context| {
        check_has_toolbar(results)?;
        results.toggle_list_view(context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(LIST_VIEW, "List View").with_icon("list-view"), Some(list_view))?;
    let group: CommandHandler = Rc::new(group_by);
    CommandDispatcher::register(app, Command::new(GROUP_BY, "Group by").with_parameters(GROUPING_PARAMETERS), Some(group))?;
    CommandDispatcher::register_placeholder(app, Command::new(GROUP_BY_OTHER_PARTS, "Group by Paths or Containing Types"))?;
    let toggle: CommandHandler = Rc::new(|arguments, run_app| {
        let name = required(arguments, "column")?;
        if !COLUMNS.iter().any(|(id, _)| *id == name) {
            return Err(format!("There is no column called \"{name}\"."));
        }
        let arrangement = SettingsRegistry::get(run_app, &COLUMNS_SETTING).with_toggled(name);
        SettingsRegistry::set(run_app, &COLUMNS_SETTING, arrangement);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_COLUMN, "Show or Hide Symbol Results Column").with_parameters(COLUMN_PARAMETERS), Some(toggle))?;
    let lock: CommandHandler = Rc::new(|_, run_app| {
        let arrangement = SettingsRegistry::get(run_app, &COLUMNS_SETTING).with_toggled_lock();
        SettingsRegistry::set(run_app, &COLUMNS_SETTING, arrangement);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(LOCK_COLUMN_WIDTHS, "Lock column widths"), Some(lock))?;
    register_column_commands(app, ARRANGED_COLUMNS, |_| {})?;
    for id in [GROUP_BY, TOGGLE_COLUMN, LOCK_COLUMN_WIDTHS] {
        enable_while(app, id, |_, results, _| !results.is_list_view() && !results.is_by_file());
    }
    Ok(())
}

/// Checks that `results` have the toolbar whose boxes and buttons show what a command changes. A list by file has none (REFHINT-052).
fn check_has_toolbar(results: &SymbolResults) -> Result<(), String> {
    if results.is_by_file() { Err("A list of the references of a declaration has no toolbar.".to_owned()) } else { Ok(()) }
}

/// Enables the command `id` while `condition` holds for the results of the window that asks, or of those that the commands act on.
fn enable_while(app: &mut App, id: CommandId, condition: fn(&SymbolResultsWindows, &SymbolResults, &App) -> bool) {
    let enablement: ToolWindowCommandEnablement = Rc::new(move |tool_window, enabled_app| {
        let Some(windows) = SymbolResultsWindows::global(enabled_app) else { return false };
        let shown = windows.read(enabled_app);
        shown.results_in(tool_window).is_some_and(|results| condition(shown, results.read(enabled_app), enabled_app))
    });
    CommandDispatcher::set_tool_window_enablement(app, id, enablement);
}

/// Returns a handler that does `change` with the results that the commands act on.
fn changing(change: fn(&mut SymbolResults, &CommandArguments, &mut Context<'_, SymbolResults>) -> Result<(), String>) -> CommandHandler {
    Rc::new(move |arguments, app| acted_on(app)?.update(app, |results, context| change(results, arguments, context)))
}

/// Returns the windows with results.
fn windows(app: &App) -> Result<Entity<SymbolResultsWindows>, String> {
    SymbolResultsWindows::global(app).ok_or_else(not_available)
}

/// Returns the results that the commands act on: those in the open box of a hint, or of the window that was used last.
fn acted_on(app: &App) -> Result<Entity<SymbolResults>, String> {
    windows(app)?.read(app).acted_on().ok_or_else(not_available)
}

/// Returns the argument `name`, which has to be there.
fn required<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("{name} is required"))
}

/// Returns the position of the place that `arguments` name as `row`, as whoever runs the command counts them (FINDREF-022), or `None` when they name none.
fn row_argument(results: &SymbolResults, arguments: &CommandArguments, app: &App) -> Result<Option<usize>, String> {
    let Some(text) = arguments.get("row") else { return Ok(None) };
    let row = text.parse::<usize>().map_err(|_| format!("row {text} is not a whole number"))?;
    let place = ToldResults::new(results, FileAccess::now(app)).place_of_row(row);
    place.map(Some).ok_or_else(|| format!("the results have no row {row}"))
}

/// Checks that whoever runs a command knows of the group `id`.
fn check_group(results: &SymbolResults, id: &str, app: &App) -> Result<(), String> {
    let is_known = ToldResults::new(results, FileAccess::now(app)).has_group(id);
    if is_known { Ok(()) } else { Err(format!("the results have no group called {id}")) }
}

/// Runs [`OPEN_RESULT`]: goes to the place of `row`, or of the selected row, with the caret before the name (GODEF-014, FINDREF-014).
///
/// # Errors
///
/// Returns why no place could be opened: no results, no such row, no selection or no document well.
fn open_result(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let set = acted_on(app)?;
    let results = set.read(app);
    let key = results.key_to_open(row_argument(results, arguments, app)?)?;
    go_to_row(&set, key, DocumentFocus::Moves, app)?;
    if is_boxed(&set, app) {
        close_reference_list(app);
    }
    Ok(())
}

/// Returns whether `set` is the list in the open box of a hint.
fn is_boxed(set: &Entity<SymbolResults>, app: &App) -> bool {
    SymbolResultsWindows::global(app).and_then(|windows| windows.read(app).boxed()).is_some_and(|(boxed, _)| boxed == *set)
}

/// Goes to where the row `key` of `set` leads, with the focus as `focus` says.
fn go_to_row(set: &Entity<SymbolResults>, key: SymbolResultKey, focus: DocumentFocus, app: &mut App) -> Result<(), String> {
    match set.read(app).destination_of(key)? {
        RowDestination::Place(path, place) => {
            let documents = main_document_well(app).ok_or_else(|| "No document well is open.".to_owned())?;
            go_to_name(&documents, &path, place, focus, app)
        }
        RowDestination::Fold(_) => Err("no result is selected".to_owned()),
    }
}

/// Runs [`NEXT_LOCATION`] and [`PREVIOUS_LOCATION`]: selects the next row in the direction `direction` and goes there (FINDREF-015).
fn go_to_next(direction: SortDirection, app: &mut App) -> Result<(), String> {
    let set = acted_on(app)?;
    let key = set.read(app).next_stop(direction).ok_or_else(|| "There are no results to go to.".to_owned())?;
    set.update(app, |results, context| results.select_key(key, SelectionChange::Only, context));
    if let Err(reason) = go_to_row(&set, key, DocumentFocus::Moves, app) {
        // The next step goes on from here, also where there is nothing to open.
        StatusMessage::set(app, reason);
    }
    Ok(())
}

/// Runs [`TOGGLE_GROUP`] (GODEF-014).
///
/// # Errors
///
/// Returns why the group could not be toggled: no results, no `project` argument or no such group.
fn toggle_group(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let set = acted_on(app)?;
    let id = required(arguments, "project")?;
    check_group(set.read(app), id, app)?;
    set.update(app, |results, context| results.toggle_group(id, context))
}

/// Runs [`SELECT_RESULT`]. Selecting a reference alone also shows its place when its file is open, and the focus stays where it is (GODEF-014, FINDREF-013).
///
/// # Errors
///
/// Returns why the row could not be selected: no results, bad arguments or no such place or group.
fn select_result(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let set = acted_on(app)?;
    let change = match arguments.get("selection") {
        Some(name) => SelectionChange::from_name(name).ok_or_else(|| format!("{name} is not a selection change"))?,
        None => SelectionChange::Only,
    };
    let results = set.read(app);
    let row = row_argument(results, arguments, app)?;
    let group = arguments.get("group");
    if let Some(id) = group {
        check_group(results, id, app)?;
    }
    set.update(app, |changed, context| changed.select(row, group, change, context))?;
    // The box of a hint stands over the text that would move.
    let shows_place = change == SelectionChange::Only && set.read(app).searched() == SearchedRelation::References && !is_boxed(&set, app);
    if let Some(index) = row.filter(|_| shows_place) {
        show_open_place(&set, SymbolResultKey::Location(index), app);
    }
    Ok(())
}

/// Shows the place of the row `key` of `set` when its file is open, without the focus.
fn show_open_place(set: &Entity<SymbolResults>, key: SymbolResultKey, app: &mut App) {
    let Ok(RowDestination::Place(path, _)) = set.read(app).destination_of(key) else { return };
    let is_open = main_document_well(app).is_some_and(|documents| documents.read(app).find(&path).is_some());
    if is_open && let Err(reason) = go_to_row(set, key, DocumentFocus::Stays, app) {
        // The row is selected all the same.
        tracing::debug!(%reason, "the place of a selected result was not shown");
    }
}

/// Runs [`GROUP_BY`]: remembers the grouping for what the window that was used last lists (FINDREF-021).
fn group_by(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let name = required(arguments, "grouping")?;
    check_has_toolbar(acted_on(app)?.read(app))?;
    let grouping = SymbolResultGrouping::from_name(name).ok_or_else(|| format!("There is no grouping called \"{name}\"."))?;
    match acted_on(app)?.read(app).searched() {
        SearchedRelation::References => SettingsRegistry::set(app, &REFERENCES_GROUPING, grouping),
        SearchedRelation::Implementations if grouping.is_without_definitions() => SettingsRegistry::set(app, &IMPLEMENTATIONS_GROUPING, grouping),
        SearchedRelation::Implementations => return Err("Implementations are grouped by project-only or no-grouping.".to_owned()),
    }
    Ok(())
}
