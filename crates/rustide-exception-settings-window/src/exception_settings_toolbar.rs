//! The toolbar of the window (DEBUGRUN-064).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ToolbarButton, ToolbarItem, ToolbarSearchBox};

use crate::window_commands::{ADD, DELETE, EDIT_CONDITIONS, RESTORE_DEFAULTS, SEARCH, SHOW_ONLY_ENABLED};

/// Returns the toolbar's controls, left to right. The first button is checked when the window `shows_only_enabled`, and `prepare` gives the search box the
/// field that is typed into in a window.
pub(crate) fn toolbar_items(shows_only_enabled: bool, metrics: &ThemeMetrics, prepare: impl FnOnce(ToolbarSearchBox) -> ToolbarSearchBox) -> Vec<ToolbarItem> {
    vec![
        ToolbarItem::Button(ToolbarButton::new(SHOW_ONLY_ENABLED, "column-filter", "Show only the exceptions that are checked").checked(shows_only_enabled)),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(ADD, "stage", "Add an exception type")),
        ToolbarItem::Button(ToolbarButton::new(DELETE, "remove-circled", "Delete the selected exception type")),
        ToolbarItem::Button(ToolbarButton::new(EDIT_CONDITIONS, "pencil", "Edit the conditions of the selected exception")),
        ToolbarItem::Button(ToolbarButton::new(RESTORE_DEFAULTS, "restore-defaults", "Put the list and its check boxes back as they were at first")),
        ToolbarItem::SearchBox(prepare(ToolbarSearchBox::new(SEARCH, "Search Exception Settings", metrics.exception_settings_search_box_width))),
    ]
}
