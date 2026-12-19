//! The commands that the Error List has with its window only, and its context menu (ERRORLIST-046, ERRORLIST-061). Those that work on the entries without a
//! window are registered with the list itself.

use rustide_commands::{AgentAccess, Command, CommandId, MenuItem, PermissionNeed};
use rustide_user_interface::{ERROR_LIST_KEY_CONTEXT, RUN_PROGRAMS};

/// View > Error List (BUILDBASE-003).
const SHOW_ERROR_LIST: CommandId = CommandId::new("view.error-list");
/// Toolbar: the scope of the list (ERRORLIST-019).
pub(crate) const SET_SCOPE: CommandId = CommandId::new("error-list.set-scope");
/// Toolbar: Clear All Filters (ERRORLIST-020).
pub(crate) const CLEAR_ALL_FILTERS: CommandId = CommandId::new("error-list.clear-all-filters");
/// Toolbar: the source of the entries (ERRORLIST-050).
pub(crate) const SELECT_SOURCE: CommandId = CommandId::new("error-list.select-source");
/// Toolbar: the search box (ERRORLIST-022).
pub(crate) const SEARCH: CommandId = CommandId::new("error-list.search");
/// Context menu: Copy (ERRORLIST-045).
const COPY: CommandId = CommandId::new("error-list.copy");
/// Context menu: Copy Row (ERRORLIST-045).
const COPY_ROW: CommandId = CommandId::new("error-list.copy-row");
/// Context menu: Show Error Help (ERRORLIST-030).
const SHOW_HELP: CommandId = CommandId::new("error-list.show-help");
/// Context menu: Next Error (ERRORLIST-027).
const NEXT_ENTRY: CommandId = CommandId::new("error-list.next-entry");
/// Context menu: Previous Error (ERRORLIST-027).
const PREVIOUS_ENTRY: CommandId = CommandId::new("error-list.previous-entry");

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_ERROR_LIST, "Error List").with_shortcut("Ctrl+W, E").with_more_shortcuts(&["Ctrl+\\, E"]).with_icon("error-list")
}

/// Returns the commands of the toolbar and the context menu that do nothing yet. Only Show Error Help starts another program (ERRORLIST-063).
pub(crate) fn placeholder_commands() -> [Command; 9] {
    let in_the_list = |command: Command| command.with_shortcut_context(ERROR_LIST_KEY_CONTEXT);
    [
        Command::new(SET_SCOPE, "Scope"),
        Command::new(CLEAR_ALL_FILTERS, "Clear All Filters").with_icon("clear-all-filters"),
        Command::new(SELECT_SOURCE, "Source"),
        Command::new(SEARCH, "Search Error List"),
        in_the_list(Command::new(COPY, "Copy").with_shortcut("Ctrl+C").with_icon("copy")),
        in_the_list(Command::new(COPY_ROW, "Copy Row").with_shortcut("Ctrl+Shift+C")),
        in_the_list(Command::new(SHOW_HELP, "Show Error Help").with_shortcut("F1"))
            .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)])),
        Command::new(NEXT_ENTRY, "Next Error").with_shortcut("Ctrl+Shift+F12"),
        Command::new(PREVIOUS_ENTRY, "Previous Error"),
    ]
    .map(Command::not_implemented)
}

/// Returns the context menu of an entry and of a heading, which is the same (ERRORLIST-046).
pub(crate) fn context_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::Submenu { label: "Show Columns", items: Vec::new() },
        MenuItem::Submenu { label: "Grouping", items: Vec::new() },
        MenuItem::Separator,
        MenuItem::Command(COPY),
        MenuItem::Command(COPY_ROW),
        MenuItem::Command(SHOW_HELP),
        MenuItem::Separator,
        MenuItem::Command(NEXT_ENTRY),
        MenuItem::Command(PREVIOUS_ENTRY),
    ]
}
