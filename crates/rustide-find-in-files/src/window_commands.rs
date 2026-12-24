//! The commands that Find in Files has with its windows only (FINDFILES-001, FINDFILES-032, FINDFILES-061).

use std::{path::Path, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{ColumnSorting, CommandDispatcher, CommandHandler, PathDialog, SettingsRegistry, SortDirection};

use crate::{
    FindInFiles,
    chosen_folders::ChosenFolders,
    column_filters::FilteredColumn,
    file_filter::FileFilter,
    find_choice::FindChoice,
    find_commands::{enable_while, enable_while_told},
    grouping::{GROUP_BY_SETTING, GroupLevel, Grouping, LIST_VIEW_SETTING},
    look_in::LookIn,
    result_columns::{ARRANGED_COLUMNS, COLUMNS, COLUMNS_SETTING, with_toggled},
    result_set::ResultSet,
};

/// Edit > Find and Replace > Find in Files: opens the window (FINDFILES-001).
const SHOW_FIND_WINDOW: CommandId = CommandId::new("edit.find-in-files");
/// Edit > Find and Replace > Replace in Files: opens the window on its second page (FINDFILES-001).
const REPLACE_IN_FILES: CommandId = CommandId::new("edit.replace-in-files");
/// Changes one of the choices in the window (FINDFILES-061).
pub(crate) const SET_CHOICE: CommandId = CommandId::new("find-in-files.set-choice");
/// The button "...": chooses the folders to look in (FINDFILES-010).
pub(crate) const CHOOSE_FOLDERS: CommandId = CommandId::new("find-in-files.choose-folders");
/// Toolbar: opens the window with the search of the results (FINDFILES-038).
pub(crate) const MODIFY_FIND: CommandId = CommandId::new("find-in-files.modify-find");
/// Toolbar: copies the selected results (FINDFILES-034).
pub(crate) const COPY: CommandId = CommandId::new("find-in-files.copy");
/// Toolbar: which files' results are shown (FINDFILES-032).
pub(crate) const FILTER_RESULTS: CommandId = CommandId::new("find-in-files.filter-results");
/// The list of a column's values: shows or hides the results that have one of them, or all (FINDFILES-089).
pub(crate) const FILTER_COLUMN: CommandId = CommandId::new("find-in-files.filter-column");
/// The icon in the heading of a column: opens the list of its values (FINDFILES-086).
pub(crate) const SHOW_COLUMN_FILTER: CommandId = CommandId::new("find-in-files.show-column-filter");
/// The heading of a column: sorts the results by it (FINDFILES-090).
pub(crate) const SORT_RESULTS: CommandId = CommandId::new("find-in-files.sort-results");
/// Toolbar: Clear All Filters (FINDFILES-032).
pub(crate) const CLEAR_ALL_FILTERS: CommandId = CommandId::new("find-in-files.clear-all-filters");
/// Toolbar: how the results are grouped (FINDFILES-032).
pub(crate) const GROUP_BY: CommandId = CommandId::new("find-in-files.group-by");
/// Context menu: switches a level of the groups on or off (FINDFILES-074, FINDFILES-088).
pub(crate) const TOGGLE_GROUPING: CommandId = CommandId::new("find-in-files.toggle-grouping");
/// Toolbar: Keep Results (FINDFILES-037).
pub(crate) const KEEP_RESULTS: CommandId = CommandId::new("find-in-files.keep-results");
/// Shows one of the windows with results, on which the commands act then (FINDFILES-073).
pub(crate) const SHOW_RESULTS: CommandId = CommandId::new("find-in-files.show-results");
/// Context menu: shows or hides a column (FINDFILES-074).
pub(crate) const TOGGLE_COLUMN: CommandId = CommandId::new("find-in-files.toggle-column");
/// Context menu: Lock column widths (FINDFILES-074).
pub(crate) const LOCK_COLUMN_WIDTHS: CommandId = CommandId::new("find-in-files.lock-column-widths");
/// Toolbar: List View (FINDFILES-036).
pub(crate) const LIST_VIEW: CommandId = CommandId::new("find-in-files.list-view");
/// Toolbar: the search box for the results (FINDFILES-032).
pub(crate) const SEARCH_RESULTS: CommandId = CommandId::new("find-in-files.search-results");

/// The key context of the list of results, where the shortcuts for its rows work.
pub(crate) const RESULTS_KEY_CONTEXT: &str = "FindResults";

/// What [`SORT_RESULTS`] calls the direction that puts the order of the search back.
pub(crate) const UNSORTED: &str = "none";

/// Why no agent runs [`SET_CHOICE`] or changes one of the texts of the window, which that command takes over.
pub(crate) const CHOICES_ARE_THE_USERS: &str = "It changes what the user chose in the window Find and Replace. A search takes its own options.";

/// Why no agent runs [`CHOOSE_FOLDERS`].
const FOLDERS_ARE_ASKED_FOR: &str = "It opens a dialog in which the user chooses a folder. A search takes the paths of its folders as lookIn.";

/// Why no agent runs [`SHOW_COLUMN_FILTER`].
const LIST_IS_THE_USERS: &str =
    "It opens a list in which the user checks the values that are shown. The command find-in-files.filter-column shows and hides them.";

/// What [`SET_CHOICE`] calls the text in the box Look in, which can be anything while the user types it, and the label of a place (FINDFILES-082).
pub(crate) const LOOK_IN_TEXT: &str = "lookInText";

/// The input of [`SET_CHOICE`].
const CHOICE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "choice",
        description: "What to change: page, text, newText, matchCase, matchWholeWord, useRegularExpressions, preserveCase, lookIn, lookInText, includeMiscellaneousFiles, includeSubfolders, documentPart, fileTypes, appendResults or appendWindow.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "value",
        description: "What it becomes: find or replace for page, any text for text and newText, patterns such as *.cs;!*.designer.cs for fileTypes, true or false for the options, for lookIn one of entire-solution, current-project, current-directory, all-open-documents and current-document or the paths of folders, for documentPart one of entire-document, current-selection and current-block, for lookInText what is typed into that box, such as the label of a place, and the number of a window with results for appendWindow.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The input of [`FILTER_RESULTS`].
const FILTER_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "filter",
    description: "The files whose results are shown: all-files, current-document, changed-documents (the open ones with unsaved changes) or open-documents.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`FILTER_COLUMN`].
const COLUMN_FILTER_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "column",
        description: "The column whose values are meant: file, path or extension.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "value",
        description: "The value whose results are shown or hidden: the whole path for file, a folder for path, and what the name ends in, such as .cs, for extension, which is empty for a file without one. All values of the column are meant when it is left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "isShown", description: "Whether these results are shown: true or false.", kind: ParameterKind::Text, is_required: true },
];

/// The input of [`SORT_RESULTS`].
const SORTING_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "column",
        description: "The column that the results are sorted by inside of their groups: code, file, line, column, path or extension. It can be left out with the direction none.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "direction",
        description: "up for the beginning of the alphabet or the smallest number first, down for the other end first, or none for the order of the search.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The input of [`SHOW_COLUMN_FILTER`].
const FILTER_LIST_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column whose values are listed: file, path or extension.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`TOGGLE_COLUMN`].
const COLUMN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column that is hidden if it is shown, and shown if it is hidden: code, file, line, column, path or extension.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`GROUP_BY`].
const GROUPING_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "grouping",
    description: "The groups that the results stand in: path (folders), file and extension, one or several of them from the outermost on and joined by -then-, such as path-then-file, or none.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`TOGGLE_GROUPING`].
const LEVEL_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "level",
    description: "The level of the groups that is taken away if it is there, and becomes the innermost one if it is not: path, extension or file.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SEARCH_RESULTS`].
const RESULT_TEXT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "The text that the shown results have in their line or in the path of their file, whatever its capitals. With an empty one all are shown.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SHOW_RESULTS`].
const WINDOW_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "window",
    description: "The number of the window with results, as the state find-in-files.results-windows lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Returns the command that shows the window "Find and Replace".
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_FIND_WINDOW, "Find in Files").with_shortcut("Ctrl+Shift+F")
}

/// What the commands do that show a window.
pub(crate) struct ShowingHandlers {
    /// Replace in Files.
    pub(crate) show_replace: CommandHandler,
    /// Modify Find.
    pub(crate) modify_find: CommandHandler,
    /// [`SHOW_RESULTS`].
    pub(crate) show_results: CommandHandler,
    /// [`SHOW_COLUMN_FILTER`].
    pub(crate) show_column_filter: CommandHandler,
}

/// Registers the commands of the windows but the one that shows "Find and Replace". `showing` is what those do that show a window.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_window_commands(app: &mut App, service: &Entity<FindInFiles>, showing: ShowingHandlers) -> Result<(), CommandError> {
    let ShowingHandlers { show_replace, modify_find, show_results, show_column_filter } = showing;
    CommandDispatcher::register(app, Command::new(REPLACE_IN_FILES, "Replace in Files").with_shortcut("Ctrl+Shift+H"), Some(show_replace))?;
    let changed = service.clone();
    let set_choice: CommandHandler = Rc::new(move |arguments, handler_app| {
        let name = arguments.get("choice").unwrap_or_default();
        if name == LOOK_IN_TEXT {
            FindInFiles::type_look_in(&changed, arguments.get("value").unwrap_or_default(), handler_app);
            return Ok(());
        }
        let choice = FindChoice::from_name(name).ok_or_else(|| format!("There is no choice called \"{name}\"."))?;
        if let (FindChoice::Text, Some(text)) = (choice, arguments.guarded("value")) {
            FindInFiles::change_text(&changed, text.clone(), handler_app);
            return Ok(());
        }
        FindInFiles::change_choice(&changed, choice, arguments.get("value").unwrap_or_default(), handler_app)
    });
    let set_command = Command::new(SET_CHOICE, "Set Find Choice")
        .with_parameters(CHOICE_PARAMETERS)
        .with_agent_access(AgentAccess::UserOnly { reason: CHOICES_ARE_THE_USERS });
    CommandDispatcher::register(app, set_command, Some(set_choice))?;
    CommandDispatcher::register(app, Command::new(MODIFY_FIND, "Modify Find").with_icon("pencil"), Some(modify_find))?;
    enable_while(app, MODIFY_FIND, service, |_, set, _| set.has_searched());
    CommandDispatcher::register(app, Command::new(SHOW_RESULTS, "Show Find Results").with_parameters(WINDOW_PARAMETERS), Some(show_results))?;
    let copied = service.clone();
    let copy: CommandHandler = Rc::new(move |_, handler_app| copied.read(handler_app).used_last().read(handler_app).copy_selected(handler_app));
    let copy_command = Command::new(COPY, "Copy").with_shortcut("Ctrl+C").with_shortcut_context(RESULTS_KEY_CONTEXT).with_icon("copy");
    CommandDispatcher::register(app, copy_command, Some(copy))?;
    enable_while_told(app, COPY, service, ResultSet::has_selected_result);
    register_filter_commands(app, service)?;
    register_column_commands(app, service)?;
    register_column_filter_commands(app, service, show_column_filter)?;
    let looked_in = service.clone();
    let choose_folders: CommandHandler = Rc::new(move |_, handler_app| {
        let chosen = looked_in.clone();
        // Nothing is searched by it (FINDFILES-081).
        PathDialog::Folder("Look in").ask(handler_app, move |folder, chosen_app| add_folder(&chosen, &folder, chosen_app));
        Ok(())
    });
    let choose_command = Command::new(CHOOSE_FOLDERS, "Choose Search Folders...").with_agent_access(AgentAccess::UserOnly { reason: FOLDERS_ARE_ASKED_FOR });
    CommandDispatcher::register(app, choose_command, Some(choose_folders))
}

/// Adds `folder` to the folders to look in. It takes the place of another place (FINDFILES-081).
///
/// # Errors
///
/// Returns why it cannot be one of them.
fn add_folder(service: &Entity<FindInFiles>, folder: &Path, app: &mut App) -> Result<(), String> {
    let folders = match service.read(app).shown_look_in(app).1 {
        Ok(LookIn::Folders(chosen)) => chosen.with(folder)?,
        Ok(LookIn::EntireSolution | LookIn::CurrentProject | LookIn::CurrentDirectory | LookIn::AllOpenDocuments | LookIn::CurrentDocument) | Err(_) => {
            ChosenFolders::of_folder(folder)?
        }
    };
    FindInFiles::choose_look_in(service, LookIn::Folders(folders), app);
    Ok(())
}

/// Registers the commands that decide which results are shown, and how (FINDFILES-072), and whether they are kept (FINDFILES-073).
fn register_filter_commands(app: &mut App, service: &Entity<FindInFiles>) -> Result<(), CommandError> {
    // Returns a handler that does `change` with the value of the argument `name`, which has to be there.
    let changing = |name: &'static str, change: fn(&mut ResultSet, &str, &mut Context<'_, ResultSet>) -> Result<(), String>| -> CommandHandler {
        let changed = service.clone();
        Rc::new(move |arguments, handler_app| {
            let value = arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))?;
            let results = changed.read(handler_app).used_last().clone();
            results.update(handler_app, |this, context| change(this, value, context))
        })
    };
    let filter = changing("filter", |this, name, context| {
        this.filter_files(FileFilter::from_argument(name)?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(FILTER_RESULTS, "Filter Find Results").with_parameters(FILTER_PARAMETERS), Some(filter))?;
    let search = changing("text", ResultSet::filter_by_text);
    CommandDispatcher::register(app, Command::new(SEARCH_RESULTS, "Search Find Results").with_parameters(RESULT_TEXT_PARAMETERS), Some(search))?;
    let group: CommandHandler = Rc::new(move |arguments, handler_app| {
        let grouping = Grouping::from_name(arguments.get("grouping").unwrap_or_default())?;
        SettingsRegistry::set(handler_app, &GROUP_BY_SETTING, grouping);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(GROUP_BY, "Group Find Results").with_parameters(GROUPING_PARAMETERS), Some(group))?;
    let toggle_level: CommandHandler = Rc::new(move |arguments, handler_app| {
        let level = GroupLevel::from_name(arguments.get("level").unwrap_or_default())?;
        let grouping = SettingsRegistry::get(handler_app, &GROUP_BY_SETTING).with_toggled(level);
        SettingsRegistry::set(handler_app, &GROUP_BY_SETTING, grouping);
        Ok(())
    });
    let toggle_command = Command::new(TOGGLE_GROUPING, "Switch Group Level of Find Results").with_parameters(LEVEL_PARAMETERS);
    CommandDispatcher::register(app, toggle_command, Some(toggle_level))?;
    for command in [GROUP_BY, TOGGLE_GROUPING] {
        enable_while(app, command, service, |_, _, read_app| !SettingsRegistry::get(read_app, &LIST_VIEW_SETTING));
    }
    let list_view: CommandHandler = Rc::new(move |_, handler_app| {
        let is_on = SettingsRegistry::get(handler_app, &LIST_VIEW_SETTING);
        SettingsRegistry::set(handler_app, &LIST_VIEW_SETTING, !is_on);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(LIST_VIEW, "List View").with_icon("list-view"), Some(list_view))?;
    let cleared = service.clone();
    let clear: CommandHandler = Rc::new(move |_, handler_app| {
        let results = cleared.read(handler_app).used_last().clone();
        results.update(handler_app, ResultSet::clear_filters);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CLEAR_ALL_FILTERS, "Clear All Filters").with_icon("clear-all-filters"), Some(clear))?;
    enable_while_told(app, CLEAR_ALL_FILTERS, service, ResultSet::has_filters_to_clear);
    let kept = service.clone();
    let keep: CommandHandler = Rc::new(move |_, handler_app| kept.update(handler_app, FindInFiles::toggle_kept));
    CommandDispatcher::register(app, Command::new(KEEP_RESULTS, "Keep Results").with_icon("status-padlock"), Some(keep))?;
    enable_while(app, KEEP_RESULTS, service, FindInFiles::can_toggle_kept);
    Ok(())
}

/// Returns the sorting that the arguments of [`SORT_RESULTS`] name, which is `None` for the order of the search.
///
/// # Errors
///
/// Returns that there is no such column or direction, or that one of them is missing.
fn sorting_of(arguments: &CommandArguments) -> Result<Option<ColumnSorting>, String> {
    let known = |name: &str| COLUMNS.iter().find(|(id, _)| *id == name).map(|(id, _)| *id).ok_or_else(|| format!("There is no column called \"{name}\"."));
    let column = arguments.get("column").map(known).transpose()?;
    let name = arguments.get("direction").ok_or_else(|| "The argument direction is missing.".to_owned())?;
    if name == UNSORTED {
        return Ok(None);
    }
    let direction = SortDirection::from_name(name).ok_or_else(|| format!("direction must be up, down or none, not \"{name}\"."))?;
    Ok(Some(ColumnSorting { column: column.ok_or_else(|| "The argument column is missing.".to_owned())?, direction }))
}

/// Registers the commands for the filters of the columns (FINDFILES-089) and for sorting by one (FINDFILES-090), of which `show_list` is what
/// [`SHOW_COLUMN_FILTER`] does. List View has no headings.
fn register_column_filter_commands(app: &mut App, service: &Entity<FindInFiles>, show_list: CommandHandler) -> Result<(), CommandError> {
    let filtered = service.clone();
    let filter: CommandHandler = Rc::new(move |arguments, handler_app| {
        let column = FilteredColumn::from_arguments(arguments)?;
        let is_shown = arguments.get("isShown").and_then(|value| value.parse().ok()).ok_or_else(|| "isShown is either true or false.".to_owned())?;
        let results = filtered.read(handler_app).used_last().clone();
        // Whether there is such a value tells what was found.
        results.read(handler_app).check_reading(handler_app)?;
        results.update(handler_app, |this, context| this.filter_column(column, arguments.get("value"), is_shown, context))
    });
    let filter_command = Command::new(FILTER_COLUMN, "Filter Find Results by Column").with_parameters(COLUMN_FILTER_PARAMETERS);
    CommandDispatcher::register(app, filter_command, Some(filter))?;
    let sorted = service.clone();
    let sort: CommandHandler = Rc::new(move |arguments, handler_app| {
        let sorting = sorting_of(arguments)?;
        let results = sorted.read(handler_app).used_last().clone();
        results.update(handler_app, |this, context| this.sort(sorting, context));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SORT_RESULTS, "Sort Find Results").with_parameters(SORTING_PARAMETERS), Some(sort))?;
    let show_command = Command::new(SHOW_COLUMN_FILTER, "Show Filter of Results Column")
        .with_parameters(FILTER_LIST_PARAMETERS)
        .with_agent_access(AgentAccess::UserOnly { reason: LIST_IS_THE_USERS });
    CommandDispatcher::register(app, show_command, Some(show_list))?;
    enable_while(app, SHOW_COLUMN_FILTER, service, |_, _, read_app| !SettingsRegistry::get(read_app, &LIST_VIEW_SETTING));
    Ok(())
}

/// Registers the commands that change the columns of the results (FINDFILES-074, LISTCOL-011). List View has none.
fn register_column_commands(app: &mut App, service: &Entity<FindInFiles>) -> Result<(), CommandError> {
    let toggle: CommandHandler = Rc::new(move |arguments, handler_app| {
        let name = arguments.get("column").unwrap_or_default();
        let is_known = COLUMNS.iter().any(|(id, _)| *id == name);
        if !is_known {
            return Err(format!("There is no column called \"{name}\"."));
        }
        let arrangement = with_toggled(SettingsRegistry::get(handler_app, &COLUMNS_SETTING), name);
        SettingsRegistry::set(handler_app, &COLUMNS_SETTING, arrangement);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_COLUMN, "Show or Hide Results Column").with_parameters(COLUMN_PARAMETERS), Some(toggle))?;
    let lock: CommandHandler = Rc::new(move |_, handler_app| {
        let arrangement = SettingsRegistry::get(handler_app, &COLUMNS_SETTING).with_toggled_lock();
        SettingsRegistry::set(handler_app, &COLUMNS_SETTING, arrangement);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(LOCK_COLUMN_WIDTHS, "Lock column widths"), Some(lock))?;
    rustide_user_interface::register_column_commands(app, ARRANGED_COLUMNS, |_| {})?;
    for command in [TOGGLE_COLUMN, LOCK_COLUMN_WIDTHS, ARRANGED_COLUMNS.move_command.0, ARRANGED_COLUMNS.width_command.0] {
        enable_while(app, command, service, |_, _, read_app| !SettingsRegistry::get(read_app, &LIST_VIEW_SETTING));
    }
    Ok(())
}
