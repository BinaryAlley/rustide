//! The Edit menu (MENUBAR-028 to MENUBAR-032) and its commands that do nothing yet.

use std::rc::Rc;

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, MenuItem, PermissionNeed};

use crate::{
    CommandDispatcher, READ_THE_CLIPBOARD, REDO, REDO_LAST_GLOBAL_ACTION, SelectedKind, UNDO, UNDO_LAST_GLOBAL_ACTION, active_document,
    menu_group::set_submenu_visibility,
};

/// One row of the Edit menu as written in the spec: a command, a submenu or a separator.
#[derive(Debug, Clone, Copy)]
enum Row {
    /// A command, by identifier. Those of the text editor go by theirs, as the row of Solution Explorer on the View menu does.
    Run(&'static str),
    /// A submenu with this label and these rows.
    Submenu(&'static str, &'static [Self]),
    /// A separator.
    Line,
}

use Row::{Line, Run, Submenu};

/// Edit > Refactor > Rename...
const RENAME: &str = "edit.rename";

/// Where the shortcut of Rename works: in the text editor, because Solution Explorer has a Rename of its own with the same key.
const RENAME_CONTEXT: &str = "Editor";

/// The key context of the text editor, which the keys to the next and previous issue in a file and to remove parameters act in: a tool window has a command
/// of its own with the same keys.
const EDITOR_CONTEXT: &str = "Editor";

/// The Edit menu's commands that do nothing yet: identifier, label, shortcut text and icon. The text editor registers its own commands, one that does nothing
/// yet among them. A command whose keys in the product do something else in Rustide has no shortcut (MENUBAR-031).
const EDIT_NOT_IMPLEMENTED: [(&str, &str, Option<&str>, Option<&str>); 57] = [
    ("edit.go-to-text", "Go To Text...", Some("Shift+Alt+F"), None),
    ("edit.go-to-all", "Go To All...", Some("Ctrl+T"), None),
    ("edit.go-to-file", "Go To File...", None, None),
    ("edit.go-to-recent-file", "Go To Recent File...", Some("Ctrl+1, Ctrl+R"), None),
    ("edit.go-to-type", "Go To Type...", Some("Ctrl+1, Ctrl+T"), None),
    ("edit.go-to-member", "Go To Member...", Some("Alt+\\"), None),
    ("edit.go-to-symbol", "Go To Symbol...", Some("Ctrl+1, Ctrl+S"), None),
    ("edit.go-to-next-issue-in-file", "Go To Next Issue in File", Some("Alt+PgDn"), None),
    ("edit.go-to-previous-issue-in-file", "Go To Previous Issue in File", Some("Alt+PgUp"), None),
    ("edit.go-to-last-edit-location", "Go To Last Edit Location", Some("Ctrl+Shift+Bkspce"), None),
    ("edit.quick-find", "Quick Find", Some("Ctrl+F"), None),
    ("edit.find-in-files", "Find in Files", Some("Ctrl+Shift+F"), None),
    ("edit.show-clipboard-history", "Show Clipboard History", Some("Ctrl+Shift+V"), Some("paste")),
    ("edit.insert-file-as-text", "Insert File As Text...", None, None),
    ("edit.next-method", "Next Method", None, None),
    ("edit.previous-method", "Previous Method", None, None),
    ("edit.format-document", "Format Document", Some("Ctrl+E, D"), None),
    ("edit.format-selection", "Format Selection", Some("Ctrl+E, F"), None),
    ("edit.tabify-selected-lines", "Tabify Selected Lines", None, None),
    ("edit.untabify-selected-lines", "Untabify Selected Lines", None, None),
    ("edit.word-wrap", "Word Wrap", Some("Ctrl+E, W"), None),
    ("edit.incremental-search", "Incremental Search", Some("Ctrl+I"), None),
    ("edit.toggle-block-comment", "Toggle Block Comment", Some("Ctrl+Shift+/"), None),
    ("edit.sort-lines", "Sort Lines", Some("Shift+Alt+L, Shift+Alt+S"), None),
    ("edit.join-lines", "Join Lines", Some("Shift+Alt+L, Shift+Alt+J"), None),
    ("edit.next-subword", "Next subword", None, None),
    ("edit.previous-subword", "Previous subword", None, None),
    ("edit.expand-selection-to-line", "Expand Selection to Line", Some("Shift+Alt+E"), None),
    ("edit.increase-line-indent", "Increase Line Indent", None, None),
    ("edit.decrease-line-indent", "Decrease Line Indent", None, None),
    ("edit.toggle-bookmark", "Toggle Bookmark", Some("Ctrl+B, T"), None),
    ("edit.enable-all-bookmarks", "Enable All Bookmarks", None, None),
    ("edit.enable-bookmark", "Enable Bookmark", Some("Ctrl+B, E"), None),
    ("edit.previous-bookmark", "Previous Bookmark", Some("Ctrl+B, P"), None),
    ("edit.next-bookmark", "Next Bookmark", Some("Ctrl+B, N"), None),
    ("edit.clear-bookmarks", "Clear Bookmarks", Some("Ctrl+B, C"), None),
    ("edit.previous-bookmark-in-folder", "Previous Bookmark In Folder", None, None),
    ("edit.next-bookmark-in-folder", "Next Bookmark In Folder", None, None),
    ("edit.previous-bookmark-in-document", "Previous Bookmark In Document", None, None),
    ("edit.next-bookmark-in-document", "Next Bookmark In Document", None, None),
    ("edit.clear-all-bookmarks-in-document", "Clear All Bookmarks In Document", None, None),
    ("edit.add-task-list-shortcut", "Add Task List Shortcut", Some("Ctrl+K, H"), None),
    ("edit.hide-selection", "Hide Selection", None, None),
    ("edit.stop-hiding-current", "Stop Hiding Current", Some("Ctrl+M, Ctrl+U"), None),
    ("edit.sort-usings", "Sort Usings", None, None),
    ("edit.remove-and-sort-usings", "Remove and Sort Usings", Some("Ctrl+R, Ctrl+G"), None),
    ("edit.parameter-info", "Parameter Info", Some("Ctrl+K, P"), None),
    ("edit.surround-with", "Surround With...", Some("Ctrl+K, S"), None),
    ("edit.insert-snippet", "Insert Snippet...", Some("Ctrl+K, X"), None),
    ("edit.remove-last-caret", "Remove Last Caret", Some("Shift+Alt+,"), None),
    ("edit.rotate-primary-caret-down", "Rotate Primary Caret Down", None, None),
    ("edit.rotate-primary-caret-up", "Rotate Primary Caret Up", None, None),
    (RENAME, "Rename...", Some("F2"), Some("rename")),
    ("edit.encapsulate-field", "Encapsulate Field...", Some("Ctrl+R, E"), None),
    ("edit.extract-interface", "Extract Interface...", Some("Ctrl+R, I"), None),
    ("edit.remove-parameters", "Remove Parameters...", Some("Ctrl+R, V"), None),
    ("edit.reorder-parameters", "Reorder Parameters...", Some("Ctrl+R, O"), None),
];

/// The rows of the Edit menu (MENUBAR-028).
const EDIT: &[Row] = &[
    Submenu("Go To", GO_TO),
    Submenu("Find and Replace", FIND_AND_REPLACE),
    Run("edit.go-to-base"),
    Line,
    Run(UNDO.as_str()),
    Run(REDO.as_str()),
    Run(UNDO_LAST_GLOBAL_ACTION.as_str()),
    Run(REDO_LAST_GLOBAL_ACTION.as_str()),
    Line,
    Run("edit.cut"),
    Run("edit.copy"),
    Run("edit.paste"),
    Run("edit.show-clipboard-history"),
    Run("edit.duplicate"),
    Run("edit.delete"),
    Line,
    Run("edit.select-all"),
    Line,
    Run("edit.insert-file-as-text"),
    Submenu("Advanced", ADVANCED),
    Submenu("Bookmarks", BOOKMARKS),
    Submenu("Outlining", OUTLINING),
    Submenu("Completion List", COMPLETION_LIST),
    Submenu("Multiple Carets", MULTIPLE_CARETS),
    Submenu("Refactor", REFACTOR),
    Submenu("Repeated Edit Suggestions", &[]),
    Line,
    Run("edit.next-method"),
    Run("edit.previous-method"),
];

/// The commands whose rows are in the menu only while a document is active (MENUBAR-030).
const ONLY_WITH_DOCUMENT: [&str; 6] =
    ["edit.go-to-base", "edit.show-clipboard-history", "edit.duplicate", "edit.insert-file-as-text", "edit.next-method", "edit.previous-method"];

/// The submenus that are in the menu only while a document is active (MENUBAR-030).
const SUBMENUS_ONLY_WITH_DOCUMENT: [&str; 5] = ["Outlining", "Completion List", "Multiple Carets", "Refactor", "Repeated Edit Suggestions"];

/// The rows of Edit > Go To (MENUBAR-031).
const GO_TO: &[Row] = &[
    Run("edit.go-to-line"),
    Run("edit.go-to-text"),
    Run("edit.go-to-all"),
    Run("edit.go-to-file"),
    Run("edit.go-to-recent-file"),
    Run("edit.go-to-type"),
    Run("edit.go-to-member"),
    Run("edit.go-to-symbol"),
    Line,
    Run("edit.go-to-next-issue-in-file"),
    Run("edit.go-to-previous-issue-in-file"),
    Run("edit.go-to-last-edit-location"),
];

/// The rows of Edit > Find and Replace (MENUBAR-031).
const FIND_AND_REPLACE: &[Row] = &[Run("edit.quick-find"), Run("edit.quick-replace"), Run("edit.find-in-files"), Run("edit.replace-in-files")];

/// The rows of Edit > Advanced (MENUBAR-031).
const ADVANCED: &[Row] = &[
    Run("edit.format-document"),
    Run("edit.format-selection"),
    Run("edit.tabify-selected-lines"),
    Run("edit.untabify-selected-lines"),
    Run("edit.make-uppercase"),
    Run("edit.make-lowercase"),
    Run("edit.move-selected-lines-up"),
    Run("edit.move-selected-lines-down"),
    Run("edit.delete-horizontal-white-space"),
    Run("edit.expand-selection-to-containing-block"),
    Run("edit.expand-selection"),
    Run("edit.contract-selection"),
    Run("edit.view-white-space"),
    Run("edit.word-wrap"),
    Run("edit.incremental-search"),
    Run("edit.toggle-line-comment"),
    Run("edit.toggle-block-comment"),
    Run("edit.sort-lines"),
    Run("edit.join-lines"),
    Run("edit.next-subword"),
    Run("edit.previous-subword"),
    Run("edit.expand-selection-to-line"),
    Run("edit.comment-selection"),
    Run("edit.uncomment-selection"),
    Run("edit.increase-line-indent"),
    Run("edit.decrease-line-indent"),
    Submenu("Set End of Line Sequence", &[]),
    Submenu("Set Indentation", &[]),
];

/// The rows of Edit > Bookmarks (MENUBAR-031).
const BOOKMARKS: &[Row] = &[
    Run("edit.toggle-bookmark"),
    Run("edit.enable-all-bookmarks"),
    Run("edit.enable-bookmark"),
    Run("edit.previous-bookmark"),
    Run("edit.next-bookmark"),
    Run("edit.clear-bookmarks"),
    Line,
    Run("edit.previous-bookmark-in-folder"),
    Run("edit.next-bookmark-in-folder"),
    Line,
    Run("edit.previous-bookmark-in-document"),
    Run("edit.next-bookmark-in-document"),
    Run("edit.clear-all-bookmarks-in-document"),
    Line,
    Run("edit.add-task-list-shortcut"),
];

/// The rows of Edit > Outlining (MENUBAR-031). The text editor says which of Hide Selection, Stop Outlining and Start Automatic Outlining are visible.
const OUTLINING: &[Row] = &[
    Run("edit.hide-selection"),
    Run("edit.toggle-outlining-expansion"),
    Run("edit.toggle-all-outlining"),
    Run("edit.stop-outlining"),
    Run("edit.start-automatic-outlining"),
    Run("edit.stop-hiding-current"),
    Run("edit.collapse-to-definitions"),
];

/// The rows of Edit > Completion List (MENUBAR-031).
const COMPLETION_LIST: &[Row] = &[
    Run("edit.sort-usings"),
    Run("edit.remove-and-sort-usings"),
    Line,
    Run("edit.list-members"),
    Run("edit.parameter-info"),
    Run("edit.quick-info"),
    Run("edit.complete-word"),
    Run("edit.toggle-completion-mode"),
    Line,
    Run("edit.surround-with"),
    Run("edit.insert-snippet"),
];

/// The rows of Edit > Multiple Carets (MENUBAR-031).
const MULTIPLE_CARETS: &[Row] = &[
    Run("edit.insert-next-matching-caret"),
    Run("edit.insert-carets-at-all-matching"),
    Run("edit.remove-last-caret"),
    Run("edit.skip-next-matching-caret"),
    Run("edit.rotate-primary-caret-down"),
    Run("edit.rotate-primary-caret-up"),
];

/// The rows of Edit > Refactor (MENUBAR-031).
const REFACTOR: &[Row] =
    &[Run(RENAME), Line, Run("edit.encapsulate-field"), Run("edit.extract-interface"), Run("edit.remove-parameters"), Run("edit.reorder-parameters")];

/// Registers the Edit menu's commands that do nothing yet, and leaves the rows about text out of the menu while no document is active (MENUBAR-030).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_edit_menu_commands(app: &mut App) -> Result<(), CommandError> {
    for (id, label, shortcut, icon) in EDIT_NOT_IMPLEMENTED {
        let shortcut_context = match id {
            RENAME => Some(RENAME_CONTEXT),
            "edit.go-to-next-issue-in-file" | "edit.go-to-previous-issue-in-file" | "edit.remove-parameters" => Some(EDITOR_CONTEXT),
            _ => None,
        };
        let agent_access = agent_access(id);
        CommandDispatcher::register_placeholder(app, Command { shortcut, shortcut_context, icon, agent_access, ..Command::new(CommandId::new(id), label) })?;
    }
    for id in ONLY_WITH_DOCUMENT {
        CommandDispatcher::set_visibility(app, CommandId::new(id), Rc::new(|listed_app| active_document(listed_app).is_some()));
    }
    // The text editor brings both commands. Projects are not copied, and they are removed from the solution rather than deleted.
    CommandDispatcher::set_visibility(app, CommandId::new("edit.copy"), Rc::new(|listed_app| !SelectedKind::is_project_edited(listed_app)));
    CommandDispatcher::set_label(
        app,
        CommandId::new("edit.delete"),
        Rc::new(|named_app| if SelectedKind::is_project_edited(named_app) { "Remove".into() } else { "Delete".into() }),
    );
    for label in SUBMENUS_ONLY_WITH_DOCUMENT {
        set_submenu_visibility(app, label, Rc::new(|listed_app| active_document(listed_app).is_some()));
    }
    Ok(())
}

/// Returns what agents need for the command `id` (ADR 0006).
fn agent_access(id: &str) -> AgentAccess {
    match id {
        "edit.show-clipboard-history" => AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_THE_CLIPBOARD)]),
        RENAME
        | "edit.clear-all-bookmarks-in-document"
        | "edit.clear-bookmarks"
        | "edit.encapsulate-field"
        | "edit.extract-interface"
        | "edit.insert-file-as-text"
        | "edit.remove-parameters"
        | "edit.reorder-parameters" => AgentAccess::UNDECIDED,
        _ => AgentAccess::Harmless,
    }
}

/// Returns the rows of the Edit menu (MENUBAR-028).
pub(crate) fn edit_menu() -> Vec<MenuItem> {
    menu_items(EDIT)
}

/// Returns the rows of the Outlining submenu (MENUBAR-031), which the text editor's context menu shares (EDCTX-006).
pub fn outlining_menu_items() -> Vec<MenuItem> {
    menu_items(OUTLINING)
}

/// Returns `rows` as menu rows.
fn menu_items(rows: &[Row]) -> Vec<MenuItem> {
    rows.iter()
        .map(|row| match *row {
            Run(id) => MenuItem::Command(CommandId::new(id)),
            Submenu(label, rows_inside) => MenuItem::Submenu { label, items: menu_items(rows_inside) },
            Line => MenuItem::Separator,
        })
        .collect()
}
