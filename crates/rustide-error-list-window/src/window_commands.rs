//! The commands that show the Error List's window and choose its columns, and its context menu (ERRORLIST-018, ERRORLIST-046). The commands that work on the
//! entries are registered with the list itself, since they need no window (ERRORLIST-061).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{Command, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_user_interface::{
    COPY_ENTRIES, COPY_ENTRY_ROW, CommandDispatcher, CommandHandler, ERROR_COLUMNS_SETTING, ErrorColumn, ErrorGrouping, ErrorListService, GROUP_ERRORS,
    NEXT_ENTRY, PREVIOUS_ENTRY, SHOW_ENTRY_HELP, SettingsRegistry,
};

/// View > Error List (BUILDBASE-003).
const SHOW_ERROR_LIST: CommandId = CommandId::new("view.error-list");
/// Context menu: shows or hides a column (ERRORLIST-018).
const TOGGLE_COLUMN: CommandId = CommandId::new("error-list.toggle-column");
/// Context menu: the column Project Rank, which is not there yet (ERRORLIST-018).
const SHOW_PROJECT_RANK: CommandId = CommandId::new("error-list.show-project-rank");
/// Context menu: the column Category, which is not there yet (ERRORLIST-018).
const SHOW_CATEGORY: CommandId = CommandId::new("error-list.show-category");

/// The input of [`TOGGLE_COLUMN`].
const COLUMN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column that is hidden if it is shown, and shown if it is hidden: severity, code, description, project, path, file, line, column, source or tool.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_ERROR_LIST, "Error List").with_shortcut("Ctrl+W, E").with_more_shortcuts(&["Ctrl+\\, E"]).with_icon("error-list")
}

/// Registers the commands that choose the columns, and those for the two columns that are not there yet (ERRORLIST-018).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_choosing_commands(app: &mut App) -> Result<(), CommandError> {
    let toggle: CommandHandler = Rc::new(|arguments, handler_app| {
        let column = ErrorColumn::from_argument(arguments.get("column").ok_or_else(|| "The argument column is missing.".to_owned())?)?;
        let arrangement = column.toggled_in(SettingsRegistry::get(handler_app, &ERROR_COLUMNS_SETTING));
        SettingsRegistry::set(handler_app, &ERROR_COLUMNS_SETTING, arrangement);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_COLUMN, "Show or Hide Error List Column").with_parameters(COLUMN_PARAMETERS), Some(toggle))?;
    // The session does not give the references between the projects to features yet, and no source names a category.
    CommandDispatcher::register(app, Command::new(SHOW_PROJECT_RANK, "Project Rank").not_implemented(), None)?;
    CommandDispatcher::register(app, Command::new(SHOW_CATEGORY, "Category").not_implemented(), None)
}

/// Returns the context menu of an entry and of a heading, which is the same (ERRORLIST-046), as it is now: with a check mark for each column shown and for the
/// one that the entries are grouped by.
pub(crate) fn context_menu(app: &App) -> Vec<MenuItem> {
    let arrangement = SettingsRegistry::get(app, &ERROR_COLUMNS_SETTING);
    let column_rows = |column: ErrorColumn| {
        let row = MenuCommandRow::new(TOGGLE_COLUMN).with_argument("column", column.id()).with_label(column.label());
        let shown = MenuItem::CommandRow(row.with_check_mark(!column.is_hidden(&arrangement)));
        match column {
            ErrorColumn::Project => vec![shown, MenuItem::Command(SHOW_PROJECT_RANK)],
            ErrorColumn::Tool => vec![MenuItem::Command(SHOW_CATEGORY), shown],
            ErrorColumn::Severity
            | ErrorColumn::Code
            | ErrorColumn::Description
            | ErrorColumn::Path
            | ErrorColumn::File
            | ErrorColumn::Line
            | ErrorColumn::Column
            | ErrorColumn::Source => vec![shown],
        }
    };
    let grouped_by = ErrorListService::grouping(app).column();
    let group_row = |column: ErrorColumn| {
        let row = MenuCommandRow::new(GROUP_ERRORS).with_argument("column", column.id()).with_label(column.label());
        MenuItem::CommandRow(row.with_check_mark(grouped_by == Some(column)))
    };
    vec![
        MenuItem::Submenu { label: "Show Columns", items: ErrorColumn::ALL.into_iter().flat_map(column_rows).collect() },
        MenuItem::Submenu { label: "Grouping", items: ErrorGrouping::COLUMNS.map(group_row).to_vec() },
        MenuItem::Separator,
        MenuItem::Command(COPY_ENTRIES),
        MenuItem::Command(COPY_ENTRY_ROW),
        MenuItem::Command(SHOW_ENTRY_HELP),
        MenuItem::Separator,
        MenuItem::Command(NEXT_ENTRY),
        MenuItem::Command(PREVIOUS_ENTRY),
    ]
}
