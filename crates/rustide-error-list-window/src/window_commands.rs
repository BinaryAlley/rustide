//! The command that shows the Error List's window, and its context menu (ERRORLIST-046). The commands that work on the
//! entries are registered with the list itself, since they need no window (ERRORLIST-061).

use gpui::App;
use rustide_commands::{Command, CommandId, MenuCommandRow, MenuItem};
use rustide_user_interface::{
    COPY_ENTRIES, COPY_ENTRY_ROW, ErrorColumn, ErrorGrouping, ErrorListService, GROUP_ERRORS, NEXT_ENTRY, PREVIOUS_ENTRY, SHOW_ENTRY_HELP,
};

/// View > Error List (BUILDBASE-003).
const SHOW_ERROR_LIST: CommandId = CommandId::new("view.error-list");

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_ERROR_LIST, "Error List").with_shortcut("Ctrl+W, E").with_more_shortcuts(&["Ctrl+\\, E"]).with_icon("error-list")
}

/// Returns the context menu of an entry and of a heading, which is the same (ERRORLIST-046), as it is now: with a check mark at the column that
/// the entries are grouped by.
pub(crate) fn context_menu(app: &App) -> Vec<MenuItem> {
    let grouped_by = ErrorListService::grouping(app).column();
    let group_row = |column: ErrorColumn| {
        let row = MenuCommandRow::new(GROUP_ERRORS).with_argument("column", column.id()).with_label(column.label());
        MenuItem::CommandRow(row.with_check_mark(grouped_by == Some(column)))
    };
    vec![
        MenuItem::Submenu { label: "Show Columns", items: Vec::new() },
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
