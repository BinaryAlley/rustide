//! The toolbar of the window (DEBUGRUN-111).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ToolbarButton, ToolbarItem, ToolbarSearchBox};

use crate::window_commands::{FIND_NEXT, FIND_PREVIOUS, SEARCH, SHOW_EXTERNAL_CODE, VIEW_ALL_THREADS};

/// Returns the controls, left to right as in the observation. The last one is pressed while the window `shows_external_code`; the others are placeholders
/// until their stage.
pub(crate) fn toolbar_items(shows_external_code: bool, metrics: &ThemeMetrics) -> Vec<ToolbarItem> {
    vec![
        ToolbarItem::SearchBox(ToolbarSearchBox::new(SEARCH, "Search", metrics.call_stack_search_box_width).in_its_place()),
        ToolbarItem::Button(ToolbarButton::new(FIND_PREVIOUS, "find-previous", "Previous frame that was found")),
        ToolbarItem::Button(ToolbarButton::new(FIND_NEXT, "find-next", "Next frame that was found")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(VIEW_ALL_THREADS, "threads-window", "Show the frames of all threads").with_text("View all Threads")),
        ToolbarItem::Separator,
        ToolbarItem::Button(
            ToolbarButton::new(SHOW_EXTERNAL_CODE, "external-code", "List the frames whose source the debugger does not know")
                .with_text("Show External Code")
                .checked(shows_external_code),
        ),
    ]
}
