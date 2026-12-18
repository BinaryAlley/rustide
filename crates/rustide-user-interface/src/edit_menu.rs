//! The Edit menu (MENUBAR-028 to MENUBAR-032) and its commands that do nothing yet.

use gpui::App;
use rustide_commands::{Command, CommandError, CommandId, MenuItem};

use crate::{CommandDispatcher, REDO, UNDO};

/// The Edit menu's commands that do nothing yet: identifier, label, shortcut text and icon. The text editor registers its own commands, one that does nothing
/// yet among them.
const EDIT_NOT_IMPLEMENTED: [(&str, &str, Option<&str>, Option<&str>); 19] = [
    ("edit.go-to-base", "Go To Base", Some("Alt+Home"), None),
    ("edit.undo-last-global-action", "Undo Last Global Action", None, Some("undo")),
    ("edit.redo-last-global-action", "Redo Last Global Action", None, Some("redo")),
    ("edit.show-clipboard-history", "Show Clipboard History", Some("Ctrl+Shift+V"), Some("paste")),
    ("edit.insert-file-as-text", "Insert File As Text...", None, None),
    ("edit.next-method", "Next Method", None, None),
    ("edit.previous-method", "Previous Method", None, None),
    ("edit.format-document", "Format Document", None, None),
    ("edit.format-selection", "Format Selection", None, None),
    ("edit.tabify-selected-lines", "Tabify Selected Lines", None, None),
    ("edit.untabify-selected-lines", "Untabify Selected Lines", None, None),
    ("edit.view-white-space", "View White Space", None, None),
    ("edit.word-wrap", "Word Wrap", None, None),
    ("edit.increase-line-indent", "Increase Line Indent", None, None),
    ("edit.decrease-line-indent", "Decrease Line Indent", None, None),
    ("edit.hide-selection", "Hide Selection", None, None),
    ("edit.stop-hiding-current", "Stop Hiding Current", None, None),
    ("edit.parameter-info", "Parameter Info", None, None),
    ("edit.quick-info", "Quick Info", None, None),
];

/// The rows of Edit > Advanced (MENUBAR-031).
const ADVANCED: [&str; 15] = [
    "edit.format-document",
    "edit.format-selection",
    "edit.tabify-selected-lines",
    "edit.untabify-selected-lines",
    "edit.make-uppercase",
    "edit.make-lowercase",
    "edit.move-selected-lines-up",
    "edit.move-selected-lines-down",
    "edit.delete-horizontal-white-space",
    "edit.view-white-space",
    "edit.word-wrap",
    "edit.comment-selection",
    "edit.uncomment-selection",
    "edit.increase-line-indent",
    "edit.decrease-line-indent",
];

/// The rows of Edit > Outlining (MENUBAR-031).
const OUTLINING: [&str; 7] = [
    "edit.hide-selection",
    "edit.toggle-outlining-expansion",
    "edit.toggle-all-outlining",
    "edit.stop-outlining",
    "edit.stop-hiding-current",
    "edit.collapse-to-definitions",
    "edit.start-automatic-outlining",
];

/// The rows of Edit > Completion List (MENUBAR-031).
const COMPLETION_LIST: [&str; 5] = ["edit.list-members", "edit.parameter-info", "edit.quick-info", "edit.complete-word", "edit.toggle-completion-mode"];

/// The rows of Edit > Multiple Carets (MENUBAR-031).
const MULTIPLE_CARETS: [&str; 3] = ["edit.insert-next-matching-caret", "edit.skip-next-matching-caret", "edit.insert-carets-at-all-matching"];

/// Registers the Edit menu's commands that do nothing yet.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_edit_menu_commands(app: &mut App) -> Result<(), CommandError> {
    for (id, label, shortcut, icon) in EDIT_NOT_IMPLEMENTED {
        CommandDispatcher::register_placeholder(app, Command { shortcut, icon, ..Command::new(CommandId::new(id), label).not_implemented() })?;
    }
    Ok(())
}

/// Returns the rows of the Edit menu (MENUBAR-028). Those of the text editor's commands go by their identifiers, as the row of Solution Explorer on the View
/// menu does.
pub(crate) fn edit_menu() -> Vec<MenuItem> {
    let command = |id: &'static str| MenuItem::Command(CommandId::new(id));
    let submenu = |label: &'static str, rows: &[&'static str]| MenuItem::Submenu { label, items: rows.iter().copied().map(command).collect() };
    vec![
        submenu("Go To", &[]),
        submenu("Find and Replace", &[]),
        command("edit.go-to-base"),
        MenuItem::Separator,
        MenuItem::Command(UNDO),
        MenuItem::Command(REDO),
        command("edit.undo-last-global-action"),
        command("edit.redo-last-global-action"),
        MenuItem::Separator,
        command("edit.cut"),
        command("edit.copy"),
        command("edit.paste"),
        command("edit.show-clipboard-history"),
        command("edit.duplicate"),
        command("edit.delete"),
        MenuItem::Separator,
        command("edit.select-all"),
        MenuItem::Separator,
        command("edit.insert-file-as-text"),
        submenu("Advanced", &ADVANCED),
        submenu("Bookmarks", &[]),
        submenu("Outlining", &OUTLINING),
        submenu("Completion List", &COMPLETION_LIST),
        submenu("Multiple Carets", &MULTIPLE_CARETS),
        submenu("Refactor", &[]),
        submenu("Repeated Edit Suggestions", &[]),
        MenuItem::Separator,
        command("edit.next-method"),
        command("edit.previous-method"),
    ]
}
