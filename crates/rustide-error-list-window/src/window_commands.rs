//! The command that shows the Error List's window, and its context menu (ERRORLIST-046). The commands that work on the entries are registered with the list
//! itself, since they need no window (ERRORLIST-061).

use rustide_commands::{Command, CommandId, MenuItem};
use rustide_user_interface::{COPY_ENTRIES, COPY_ENTRY_ROW, NEXT_ENTRY, PREVIOUS_ENTRY, SHOW_ENTRY_HELP};

/// View > Error List (BUILDBASE-003).
const SHOW_ERROR_LIST: CommandId = CommandId::new("view.error-list");

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_ERROR_LIST, "Error List").with_shortcut("Ctrl+W, E").with_more_shortcuts(&["Ctrl+\\, E"]).with_icon("error-list")
}

/// Returns the context menu of an entry and of a heading, which is the same (ERRORLIST-046).
pub(crate) fn context_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::Submenu { label: "Show Columns", items: Vec::new() },
        MenuItem::Submenu { label: "Grouping", items: Vec::new() },
        MenuItem::Separator,
        MenuItem::Command(COPY_ENTRIES),
        MenuItem::Command(COPY_ENTRY_ROW),
        MenuItem::Command(SHOW_ENTRY_HELP),
        MenuItem::Separator,
        MenuItem::Command(NEXT_ENTRY),
        MenuItem::Command(PREVIOUS_ENTRY),
    ]
}
