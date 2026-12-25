//! The toolbar of the windows (VARIABLES-003).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ToolWindowId, ToolbarButton, ToolbarDropDownBox, ToolbarItem, ToolbarSearchBox};

use crate::window_commands::{SEARCH, SEARCH_DEPTH, SEARCH_NEXT, SEARCH_PREVIOUS, SHOW_ONLY_PINNED, SHOW_PINNED_NAMES};

/// Returns the controls of the toolbar of `tool_window`, left to right as in the observation. All of them are placeholders until their stage.
pub(crate) fn toolbar_items(metrics: &ThemeMetrics, tool_window: ToolWindowId) -> Vec<ToolbarItem> {
    let items = [
        ToolbarItem::SearchBox(ToolbarSearchBox::new(SEARCH, "Search (Ctrl+E)", metrics.variables_search_box_width).in_its_place()),
        ToolbarItem::Button(ToolbarButton::new(SEARCH_PREVIOUS, "navigate-backward", "Previous variable that was found")),
        ToolbarItem::Button(ToolbarButton::new(SEARCH_NEXT, "navigate-forward", "Next variable that was found")),
        ToolbarItem::DropDownBox(
            ToolbarDropDownBox::new(SEARCH_DEPTH, "3", "How many levels of members the search looks into", metrics.variables_depth_box_width)
                .with_label("Search Depth:", "variables-search-depth"),
        ),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(SHOW_ONLY_PINNED, "pin", "Show only pinned members")),
        ToolbarItem::Button(ToolbarButton::new(SHOW_PINNED_NAMES, "pin-lying", "Show the names of pinned members in values")),
    ];
    items.into_iter().map(|item| item.of_tool_window(tool_window)).collect()
}
