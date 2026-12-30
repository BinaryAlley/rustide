//! The rows of the context menu of a document tab (DOCWELL-057, DOCWELL-058).

use std::path::Path;

use gpui::App;
use rustide_commands::{CommandId, MenuCommandRow, MenuItem};

use crate::{
    CLOSE_DOCUMENT, DocumentWell, FLOAT_ALL_DOCUMENTS, FLOAT_DOCUMENT, KEEP_TAB_OPEN, PIN_TAB, SAVE, SettingsRegistry, SplitAxis,
    document_group_commands::{
        MOVE_ALL_TO_NEXT_DOCUMENT_GROUP, MOVE_ALL_TO_PREVIOUS_DOCUMENT_GROUP, MOVE_TO_NEXT_DOCUMENT_GROUP, MOVE_TO_PREVIOUS_DOCUMENT_GROUP,
        NEW_HORIZONTAL_DOCUMENT_GROUP, NEW_VERTICAL_DOCUMENT_GROUP,
    },
    document_tab_commands::{
        CLOSE_ALL_BUT_PINNED, CLOSE_ALL_TABS, CLOSE_DOCUMENT_TABS, CLOSE_OTHER_TABS, COPY_FULL_PATH, OPEN_CONTAINING_FOLDER, RESTORE_CLOSED_TAB,
        SHOW_TABS_IN_MULTIPLE_ROWS, TOGGLE_MULTIPLE_ROWS_WITH_MOUSE_WHEEL,
    },
    document_well_settings::{MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS, TABS_IN_MULTIPLE_ROWS},
    floating_document::DocumentArea,
};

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
        MenuItem::CommandRow(of_this_tab(FLOAT_DOCUMENT)),
        MenuItem::Command(FLOAT_ALL_DOCUMENTS),
        MenuItem::Separator,
    ]);
    if tab.is_preview {
        rows.push(MenuItem::CommandRow(of_this_tab(KEEP_TAB_OPEN)));
    }
    rows.push(MenuItem::CommandRow(of_this_tab(PIN_TAB).with_label(if tab.is_pinned { "Unpin Tab" } else { "Pin Tab" })));
    // A submenu without rows is not implemented.
    let submenu = |label| MenuItem::Submenu { label, items: Vec::new() };
    rows.extend([submenu("Set Tab Color"), MenuItem::Separator, submenu("Git"), MenuItem::Separator]);
    let group_commands = document_group_commands(well, path);
    if !group_commands.is_empty() {
        rows.extend(group_commands.into_iter().map(|command| MenuItem::CommandRow(of_this_tab(command))));
        rows.push(MenuItem::Separator);
    }
    rows.push(submenu("Set Tab Layout"));
    rows.extend(rows_about_tab_rows(app));
    rows
}

/// Returns the commands of the rows about groups of documents that the tab of the document at `path` has in `well`: those that can do something with it
/// (DOCWELL-078).
fn document_group_commands(well: &DocumentWell, path: &Path) -> Vec<CommandId> {
    let Some(group) = well.group_of(path) else { return Vec::new() };
    let has_other_tabs = well.tabs_in(DocumentArea::Group(group)).nth(1).is_some();
    let [has_next, has_previous] = [true, false].map(|is_forward| well.has_neighbor_group(path, is_forward));
    let rows = [
        (NEW_HORIZONTAL_DOCUMENT_GROUP, well.can_part_group(path, SplitAxis::Column)),
        (NEW_VERTICAL_DOCUMENT_GROUP, well.can_part_group(path, SplitAxis::Row)),
        (MOVE_TO_NEXT_DOCUMENT_GROUP, has_next),
        (MOVE_ALL_TO_NEXT_DOCUMENT_GROUP, has_next && has_other_tabs),
        (MOVE_TO_PREVIOUS_DOCUMENT_GROUP, has_previous),
        (MOVE_ALL_TO_PREVIOUS_DOCUMENT_GROUP, has_previous && has_other_tabs),
    ];
    rows.into_iter().filter(|(_, is_shown)| *is_shown).map(|(command, _)| command).collect()
}

/// Returns the last two rows, which switch the settings about the rows of tabs and are the same for every tab.
fn rows_about_tab_rows(app: &App) -> [MenuItem; 2] {
    let switch = |command, is_on| MenuItem::CommandRow(MenuCommandRow::new(command).with_check_mark(is_on));
    [
        switch(SHOW_TABS_IN_MULTIPLE_ROWS, SettingsRegistry::get(app, &TABS_IN_MULTIPLE_ROWS)),
        switch(TOGGLE_MULTIPLE_ROWS_WITH_MOUSE_WHEEL, SettingsRegistry::get(app, &MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS)),
    ]
}
