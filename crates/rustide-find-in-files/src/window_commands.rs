//! The commands that Find in Files has with its windows only (FINDFILES-001, FINDFILES-032, FINDFILES-061).

use std::{path::Path, rc::Rc};

use gpui::{App, Context, Entity, PathPromptOptions};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandHandler, SettingsRegistry, StatusMessage};

use crate::{
    FindInFiles,
    chosen_folders::ChosenFolders,
    file_filter::FileFilter,
    find_choice::FindChoice,
    find_commands::{NEXT_RESULT, PREVIOUS_RESULT, enable_while},
    grouping::{GROUP_BY_SETTING, Grouping, LIST_VIEW_SETTING},
    look_in::LookIn,
    result_columns::{CODE, COLUMNS, COLUMNS_SETTING},
    result_set::ResultSet,
    search_choices::SearchChoices,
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
/// Toolbar: Clear All Filters (FINDFILES-032).
pub(crate) const CLEAR_ALL_FILTERS: CommandId = CommandId::new("find-in-files.clear-all-filters");
/// Toolbar: how the results are grouped (FINDFILES-032).
pub(crate) const GROUP_BY: CommandId = CommandId::new("find-in-files.group-by");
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

/// Why no agent runs [`SET_CHOICE`].
const CHOICES_ARE_THE_USERS: &str = "It changes what the user chose in the window Find and Replace. A search takes its own options.";

/// Why no agent runs [`CHOOSE_FOLDERS`].
const FOLDERS_ARE_ASKED_FOR: &str = "It opens a dialog in which the user chooses a folder. A search takes the paths of its folders as lookIn.";

/// The input of [`SET_CHOICE`].
const CHOICE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "choice",
        description: "What to change: page, text, newText, matchCase, matchWholeWord, useRegularExpressions, preserveCase, lookIn, includeMiscellaneousFiles, fileTypes, appendResults or appendWindow.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "value",
        description: "What it becomes: find or replace for page, any text for text and newText, patterns such as *.cs;!*.designer.cs for fileTypes, true or false for the options, for lookIn one of entire-solution, current-project, current-directory, all-open-documents and current-document or the paths of folders, and the number of a window with results for appendWindow.",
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

/// The input of [`TOGGLE_COLUMN`].
const COLUMN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column that is hidden if it is shown, and shown if it is hidden: file, line or column. The column code is always there.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`GROUP_BY`].
const GROUPING_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "grouping",
    description: "The groups that the results stand in: path (folders), path-then-file (folders and files) or none.",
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
}

/// Registers the commands of the windows but the one that shows "Find and Replace". `showing` is what those do that show a window.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_window_commands(app: &mut App, service: &Entity<FindInFiles>, showing: ShowingHandlers) -> Result<(), CommandError> {
    let ShowingHandlers { show_replace, modify_find, show_results } = showing;
    CommandDispatcher::register(app, Command::new(REPLACE_IN_FILES, "Replace in Files").with_shortcut("Ctrl+Shift+H"), Some(show_replace))?;
    let changed = service.clone();
    let set_choice: CommandHandler = Rc::new(move |arguments, handler_app| {
        let name = arguments.get("choice").unwrap_or_default();
        let choice = FindChoice::from_name(name).ok_or_else(|| format!("There is no choice called \"{name}\"."))?;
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
    enable_while(app, COPY, service, |_, set, _| set.has_selected_result());
    register_filter_commands(app, service)?;
    register_column_commands(app, service)?;
    let choose_folders: CommandHandler = Rc::new(|_, handler_app| {
        ask_for_folder(handler_app);
        Ok(())
    });
    let choose_command = Command::new(CHOOSE_FOLDERS, "Choose Search Folders...").with_agent_access(AgentAccess::UserOnly { reason: FOLDERS_ARE_ASKED_FOR });
    CommandDispatcher::register(app, choose_command, Some(choose_folders))
}

/// Opens the operating system's dialog for a folder. The one that the user chooses there joins the folders to look in, or takes the place of another place
/// (FINDFILES-081). Nothing is searched.
fn ask_for_folder(app: &mut App) {
    let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Look in".into()) };
    let receiver = app.prompt_for_paths(options);
    app.spawn(async move |task_app| {
        let folder = match receiver.await {
            Ok(Ok(Some(mut paths))) => paths.pop(),
            Ok(Ok(None)) | Err(_) => None,
            Ok(Err(error)) => {
                tracing::warn!(%error, "the dialog for a folder failed");
                None
            }
        };
        if let Some(path) = folder {
            task_app.update(|chosen_app| {
                if let Err(message) = add_folder(&path, chosen_app) {
                    StatusMessage::set(chosen_app, message);
                }
            });
        }
    })
    .detach();
}

/// Adds `folder` to the folders to look in.
///
/// # Errors
///
/// Returns why it cannot be one of them.
fn add_folder(folder: &Path, app: &mut App) -> Result<(), String> {
    let folders = match SearchChoices::chosen_last(app).look_in {
        LookIn::Folders(chosen) => chosen.with(folder)?,
        LookIn::EntireSolution | LookIn::CurrentProject | LookIn::CurrentDirectory | LookIn::AllOpenDocuments | LookIn::CurrentDocument => {
            ChosenFolders::of_folder(folder)?
        }
    };
    SearchChoices::keep_look_in(app, LookIn::Folders(folders));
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
        let grouping = Grouping::from_argument(arguments.get("grouping").unwrap_or_default())?;
        SettingsRegistry::set(handler_app, &GROUP_BY_SETTING, grouping);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(GROUP_BY, "Group Find Results").with_parameters(GROUPING_PARAMETERS), Some(group))?;
    enable_while(app, GROUP_BY, service, |_, _, read_app| !SettingsRegistry::get(read_app, &LIST_VIEW_SETTING));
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
    enable_while(app, CLEAR_ALL_FILTERS, service, |_, set, _| set.has_filters());
    let kept = service.clone();
    let keep: CommandHandler = Rc::new(move |_, handler_app| kept.update(handler_app, FindInFiles::toggle_kept));
    CommandDispatcher::register(app, Command::new(KEEP_RESULTS, "Keep Results").with_icon("status-padlock"), Some(keep))?;
    enable_while(app, KEEP_RESULTS, service, FindInFiles::can_toggle_kept);
    Ok(())
}

/// Registers the commands that change the columns of the results (FINDFILES-074). List View has none.
fn register_column_commands(app: &mut App, service: &Entity<FindInFiles>) -> Result<(), CommandError> {
    let toggle: CommandHandler = Rc::new(move |arguments, handler_app| {
        let name = arguments.get("column").unwrap_or_default();
        let is_known = COLUMNS.iter().any(|(id, _)| *id == name);
        if name == CODE {
            return Err("The column code is always there.".to_owned());
        }
        if !is_known {
            return Err(format!("There is no column called \"{name}\"."));
        }
        let arrangement = SettingsRegistry::get(handler_app, &COLUMNS_SETTING).with_toggled(name);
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
    for command in [TOGGLE_COLUMN, LOCK_COLUMN_WIDTHS] {
        enable_while(app, command, service, |_, _, read_app| !SettingsRegistry::get(read_app, &LIST_VIEW_SETTING));
    }
    Ok(())
}

/// Returns the context menu of the results as it is now (FINDFILES-040).
pub(crate) fn results_menu(app: &App) -> Vec<MenuItem> {
    let arrangement = SettingsRegistry::get(app, &COLUMNS_SETTING);
    let chosen = SettingsRegistry::get(app, &GROUP_BY_SETTING);
    let column = |(id, heading): (&'static str, &'static str)| {
        let row = MenuCommandRow::new(TOGGLE_COLUMN).with_argument("column", id).with_label(heading);
        MenuItem::CommandRow(row.with_check_mark(!arrangement.is_hidden(id)).available_when(id != CODE))
    };
    let grouping = |one: Grouping| {
        let row = MenuCommandRow::new(GROUP_BY).with_argument("grouping", one.name()).with_label(one.label());
        MenuItem::CommandRow(row.with_check_mark(one == chosen))
    };
    vec![
        MenuItem::Submenu { label: "Show Columns", items: COLUMNS.map(column).to_vec() },
        MenuItem::Submenu { label: "Grouping", items: Grouping::ALL.map(grouping).to_vec() },
        MenuItem::CommandRow(MenuCommandRow::new(LOCK_COLUMN_WIDTHS).with_check_mark(arrangement.are_widths_locked())),
        MenuItem::Separator,
        MenuItem::Command(COPY),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(PREVIOUS_RESULT).with_label("Go To Previous Location")),
        MenuItem::CommandRow(MenuCommandRow::new(NEXT_RESULT).with_label("Go To Next Location")),
    ]
}
