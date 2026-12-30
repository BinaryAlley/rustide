//! The rows of the context menu of a document tab (DOCWELL-057, DOCWELL-058).

use std::path::Path;

use gpui::App;
use rustide_commands::{CommandId, MenuCommandRow, MenuItem};

use crate::{
    CLOSE_DOCUMENT, DocumentWell, KEEP_TAB_OPEN, PIN_TAB, SAVE, SettingsRegistry,
    document_tab_commands::{
        CLOSE_ALL_BUT_PINNED, CLOSE_ALL_TABS, CLOSE_DOCUMENT_TABS, CLOSE_OTHER_TABS, COPY_FULL_PATH, NEW_HORIZONTAL_DOCUMENT_GROUP,
        NEW_VERTICAL_DOCUMENT_GROUP, OPEN_CONTAINING_FOLDER, RESTORE_CLOSED_TAB, SHOW_TABS_IN_MULTIPLE_ROWS, TOGGLE_MULTIPLE_ROWS_WITH_MOUSE_WHEEL,
    },
    document_well_settings::{MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS, TABS_IN_MULTIPLE_ROWS},
    window_menu::FLOAT_DOCUMENT,
};

/// Lets every document float in a window of its own.
const FLOAT_ALL_DOCUMENTS: CommandId = CommandId::new("window.float-all-documents");

/// Returns the rows of the context menu of the tab that the document at `path` has in `well`, or none when it has no tab. The rows about this document name it,
/// so that they act on it whatever is active when one is chosen.
pub(crate) fn document_tab_menu(well: &DocumentWell, path: &Path, app: &App) -> Vec<MenuItem> {
    let Some(tab) = well.tabs().find(|tab| tab.entry.path() == path) else { return Vec::new() };
    let path_text = path.to_string_lossy();
    let of_this_tab = |command| MenuCommandRow::new(command).with_argument("path", &path_text);
    let is_file = tab.entry.is_file_document();
    let mut rows = vec![
        MenuItem::CommandRow(of_this_tab(SAVE).with_own_label(format!("Save {}", tab.entry.title(app)))),
        MenuItem::CommandRow(of_this_tab(CLOSE_DOCUMENT).with_label("Close").without_icon()),
        MenuItem::Command(CLOSE_ALL_TABS),
        MenuItem::Command(CLOSE_DOCUMENT_TABS),
        MenuItem::CommandRow(of_this_tab(CLOSE_OTHER_TABS)),
    ];
    if well.tabs().any(|other| other.is_pinned) {
        rows.push(MenuItem::Command(CLOSE_ALL_BUT_PINNED));
    }
    rows.extend([
        MenuItem::Command(RESTORE_CLOSED_TAB),
        MenuItem::Separator,
        MenuItem::CommandRow(of_this_tab(COPY_FULL_PATH).available_when(is_file)),
        MenuItem::CommandRow(of_this_tab(OPEN_CONTAINING_FOLDER).available_when(is_file)),
        MenuItem::Separator,
        MenuItem::CommandRow(of_this_tab(FLOAT_DOCUMENT).with_label("Float")),
        MenuItem::CommandRow(MenuCommandRow::new(FLOAT_ALL_DOCUMENTS).with_label("Float All")),
        MenuItem::Separator,
    ]);
    if tab.is_preview {
        rows.push(MenuItem::CommandRow(of_this_tab(KEEP_TAB_OPEN)));
    }
    rows.push(MenuItem::CommandRow(of_this_tab(PIN_TAB).with_label(if tab.is_pinned { "Unpin Tab" } else { "Pin Tab" })));
    rows.extend(rows_below_the_pin(app));
    rows
}

/// Returns the rows below the one that pins the tab, which are the same for every tab. A submenu without rows is not implemented.
fn rows_below_the_pin(app: &App) -> [MenuItem; 10] {
    let submenu = |label| MenuItem::Submenu { label, items: Vec::new() };
    let switch = |command, is_on| MenuItem::CommandRow(MenuCommandRow::new(command).with_check_mark(is_on));
    [
        submenu("Set Tab Color"),
        MenuItem::Separator,
        submenu("Git"),
        MenuItem::Separator,
        MenuItem::Command(NEW_HORIZONTAL_DOCUMENT_GROUP),
        MenuItem::Command(NEW_VERTICAL_DOCUMENT_GROUP),
        MenuItem::Separator,
        submenu("Set Tab Layout"),
        switch(SHOW_TABS_IN_MULTIPLE_ROWS, SettingsRegistry::get(app, &TABS_IN_MULTIPLE_ROWS)),
        switch(TOGGLE_MULTIPLE_ROWS_WITH_MOUSE_WHEEL, SettingsRegistry::get(app, &MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS)),
    ]
}
