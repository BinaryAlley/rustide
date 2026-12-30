//! The rows of the Window menu that are about tool windows, the layout and the open documents (DOCK-037).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandId, MenuCommandRow, MenuItem};

use crate::{
    ACTIVATE_DOCUMENT, AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DOCK_DOCUMENT, DockingService, DocumentEntry, FLOAT, FLOAT_DOCUMENT, GroupPlace,
    MenuGroup, PIN_TAB, RESET_WINDOW_LAYOUT, SettingsRegistry, SubmenuRowsReader, ToolWindowInUse, active_document,
    environment_settings::WINDOW_MENU_ITEM_COUNT, main_document_well, register_menu_group, register_menu_group_rows, tool_window_frame::position_menu_items,
};

/// Keeps the layout of the tool windows under a name.
const SAVE_WINDOW_LAYOUT: CommandId = CommandId::new("window.save-window-layout");

/// Renames and deletes the layouts that were kept.
const MANAGE_WINDOW_LAYOUTS: CommandId = CommandId::new("window.manage-window-layouts");

/// Shows the names of the hidden windows on the edges of the main window, or not.
const SHOW_SIDEBAR_TABS: CommandId = CommandId::new("window.show-sidebar-tabs");

/// Hides every docked tool window.
const AUTO_HIDE_ALL: CommandId = CommandId::new("window.auto-hide-all");

/// Closes every tab of the document well.
const CLOSE_ALL_TABS: CommandId = CommandId::new("window.close-all-tabs");

/// Closes the tabs of the documents only.
const CLOSE_DOCUMENT_TABS: CommandId = CommandId::new("window.close-document-tabs");

/// Opens the document again that was closed last.
const RESTORE_CLOSED_TAB: CommandId = CommandId::new("window.restore-closed-tab");

/// Lists every open window.
const WINDOWS: CommandId = CommandId::new("window.windows");

/// The commands of the menu that do nothing yet, each with its label.
const NOT_IMPLEMENTED: [(CommandId, &str); 7] = [
    (SAVE_WINDOW_LAYOUT, "Save Window Layout"),
    (MANAGE_WINDOW_LAYOUTS, "Manage Window Layouts"),
    (SHOW_SIDEBAR_TABS, "Show Sidebar Tabs"),
    (AUTO_HIDE_ALL, "Auto Hide All"),
    (CLOSE_ALL_TABS, "Close All Tabs"),
    (CLOSE_DOCUMENT_TABS, "Close Document Tabs"),
    (WINDOWS, "Windows..."),
];

/// Where the user works, which decides what the menu holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkPlace {
    /// In a tool window.
    ToolWindow,
    /// In the active document.
    Document,
    /// In neither, because no document is open.
    Nowhere,
}

impl WorkPlace {
    /// Returns where the user works now.
    fn now(app: &App) -> Self {
        if ToolWindowInUse::current(app).is_some() {
            Self::ToolWindow
        } else if active_document(app).is_some() {
            Self::Document
        } else {
            Self::Nowhere
        }
    }
}

/// Registers the groups of the Window menu below the one with Split, which comes with the editor, and the commands in them that do nothing yet.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or groups is already registered.
pub(crate) fn register_window_menu(app: &mut App, docking: &Entity<DockingService>) -> Result<(), CommandError> {
    for (id, label) in NOT_IMPLEMENTED {
        CommandDispatcher::register_placeholder(app, Command::new(id, label))?;
    }
    CommandDispatcher::register_placeholder(app, Command::new(RESTORE_CLOSED_TAB, "Restore Closed Tab").with_shortcut("Ctrl+K, Ctrl+Z"))?;
    let docking = docking.clone();
    register_group(app, "window.place", 200, Vec::new())?;
    register_rows(app, "window.place", Rc::new(move |rows_app| place_rows(&docking, rows_app)))?;
    register_group(app, "window.tab", 300, Vec::new())?;
    register_rows(app, "window.tab", Rc::new(tab_rows))?;
    let layouts = vec![
        MenuItem::Command(SAVE_WINDOW_LAYOUT),
        MenuItem::Submenu { label: "Apply Window Layout", items: Vec::new() },
        MenuItem::Command(MANAGE_WINDOW_LAYOUTS),
        MenuItem::Command(RESET_WINDOW_LAYOUT),
    ];
    register_group(app, "window.layouts", 400, layouts)?;
    let all_windows = vec![
        MenuItem::CommandRow(MenuCommandRow::new(SHOW_SIDEBAR_TABS).with_check_mark(true)),
        MenuItem::Command(AUTO_HIDE_ALL),
        MenuItem::Command(CLOSE_ALL_TABS),
        MenuItem::Command(CLOSE_DOCUMENT_TABS),
        MenuItem::Command(RESTORE_CLOSED_TAB),
    ];
    register_group(app, "window.all-windows", 500, all_windows)?;
    register_group(app, "window.documents", 600, Vec::new())?;
    register_rows(app, "window.documents", Rc::new(document_rows))
}

/// Registers the group `id` of the menu at `place` with the rows `items`.
fn register_group(app: &mut App, id: &'static str, place: u32, items: Vec<MenuItem>) -> Result<(), CommandError> {
    let group = MenuGroup { id, menu: &["Window"], place: GroupPlace::new(place), items };
    register_menu_group(app, group).map_err(|_| CommandError::DuplicateId { id: CommandId::new(id) })
}

/// Makes the group `id` take its rows from `rows` each time the menu opens.
fn register_rows(app: &mut App, id: &'static str, rows: SubmenuRowsReader) -> Result<(), CommandError> {
    register_menu_group_rows(app, id, rows).map_err(|_| CommandError::DuplicateId { id: CommandId::new(id) })
}

/// Returns the rows that move the window that the user works in. They name the tool window, because the open menu has the focus.
fn place_rows(docking: &Entity<DockingService>, app: &App) -> Vec<MenuItem> {
    if let Some(id) = ToolWindowInUse::current(app) {
        let row =
            |command, is_available| MenuItem::CommandRow(MenuCommandRow::new(command).with_argument("toolWindow", id.as_str()).available_when(is_available));
        return position_menu_items(docking.read(app), id)
            .into_iter()
            .map(|item| match item {
                MenuItem::Command(command) => row(command, true),
                MenuItem::DisabledCommand(command) => row(command, false),
                MenuItem::CommandRow(_) | MenuItem::Submenu { .. } | MenuItem::Separator => item,
            })
            .collect();
    }
    if WorkPlace::now(app) == WorkPlace::Document {
        let is_floating = active_document(app).zip(main_document_well(app)).is_some_and(|(active, well)| well.read(app).is_floating(active.path()));
        let dock = if is_floating { MenuItem::Command(DOCK_DOCUMENT) } else { MenuItem::DisabledCommand(DOCK) };
        return vec![MenuItem::Command(FLOAT_DOCUMENT), dock, MenuItem::DisabledCommand(AUTO_HIDE)];
    }
    [FLOAT, DOCK, AUTO_HIDE, CLOSE_TOOL_WINDOW].map(MenuItem::DisabledCommand).to_vec()
}

/// Returns the rows about the tab of the active document.
fn tab_rows(app: &App) -> Vec<MenuItem> {
    if WorkPlace::now(app) == WorkPlace::Document {
        vec![MenuItem::Command(PIN_TAB), MenuItem::Submenu { label: "Set Tab Color", items: Vec::new() }]
    } else {
        vec![MenuItem::DisabledCommand(PIN_TAB)]
    }
}

/// Returns a row for each of the first open documents, as many as the setting says (OPTENV-026), and the one that lists all windows.
fn document_rows(app: &App) -> Vec<MenuItem> {
    let count = SettingsRegistry::get(app, &WINDOW_MENU_ITEM_COUNT).get();
    let mut rows = Vec::new();
    if let Some(well) = main_document_well(app) {
        let well = well.read(app);
        let active = well.active().map(DocumentEntry::path);
        for (number, entry) in (1_u32..).zip(well.documents().into_iter().take(count)) {
            let row = MenuCommandRow::new(ACTIVATE_DOCUMENT)
                .with_argument("path", &entry.path().to_string_lossy())
                .with_own_label(format!("{number} {}", entry.label(app)))
                .with_check_mark(active == Some(entry.path()));
            rows.push(MenuItem::CommandRow(if let Some(digit) = char::from_digit(number, 10) { row.with_access_key(digit) } else { row }));
        }
    }
    rows.push(MenuItem::Command(WINDOWS));
    rows
}
