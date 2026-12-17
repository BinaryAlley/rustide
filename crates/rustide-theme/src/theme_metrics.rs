//! The [`ThemeMetrics`] type.

use crate::LogicalPixels;

/// The sizes and spacing of a theme.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeMetrics {
    /// The row under the title bar that holds the menu strip.
    pub menu_strip_height: LogicalPixels,
    /// The space on each side of a top-level menu label.
    pub menu_item_padding: LogicalPixels,
    /// The height of a highlighted top-level menu item's box.
    pub menu_item_highlight_height: LogicalPixels,
    /// The space between the window edge and the first menu, and around the dock area.
    pub frame_margin: LogicalPixels,
    /// The toolbar row under the menu strip.
    pub toolbar_row_height: LogicalPixels,
    /// The gap between the toolbar row and the dock area.
    pub toolbar_gap: LogicalPixels,
    /// The splitter between the document area and a tool window pane.
    pub splitter_width: LogicalPixels,
    /// The part of the window's width a tool window pane docked at a side takes by default, from 0 to 1.
    pub side_pane_width_fraction: f32,
    /// The strips of auto-hidden tool window tabs at the bottom and right.
    pub auto_hide_strip: LogicalPixels,
    /// The status bar.
    pub status_bar_height: LogicalPixels,
    /// A tool window's title bar, including the accent line.
    pub tool_window_title_height: LogicalPixels,
    /// The accent line at the top of the active tool window's title bar.
    pub accent_line_height: LogicalPixels,
    /// A tool window's toolbar band.
    pub tool_window_toolbar_height: LogicalPixels,
    /// A toolbar button.
    pub toolbar_button_width: LogicalPixels,
    /// A search box.
    pub search_box_height: LogicalPixels,
    /// A tree row.
    pub tree_row_height: LogicalPixels,
    /// The indentation of each tree level.
    pub tree_indent: LogicalPixels,
    /// An icon.
    pub icon_size: LogicalPixels,
    /// A row of a drop-down or context menu.
    pub menu_row_height: LogicalPixels,
    /// The icon column of a menu.
    pub menu_icon_column: LogicalPixels,
    /// The space between the longest label and the shortcut column of a menu.
    pub menu_shortcut_gap: LogicalPixels,
    /// The space after the longest shortcut of a menu.
    pub menu_trailing_space: LogicalPixels,
    /// A menu separator's slot.
    pub menu_separator_height: LogicalPixels,
    /// A menu's shadow.
    pub menu_shadow: LogicalPixels,
    /// The height of the tab strip of a tool window group (DOCK-005).
    pub tab_strip_height: LogicalPixels,
    /// The space on each side of a tab's label, half the gap between two labels.
    pub tab_padding: LogicalPixels,
    /// The side of a square dock target.
    pub dock_target_size: LogicalPixels,
    /// The gap between dock targets in the cross.
    pub dock_target_gap: LogicalPixels,
    /// The margin of the plate around the cross of dock targets.
    pub dock_plate_margin: LogicalPixels,
    /// The distance of an edge dock target from the main window's edge.
    pub edge_target_inset: LogicalPixels,
    /// The width of the drop preview's border.
    pub drop_preview_border: LogicalPixels,
    /// The thickness of the bar that marks an auto-hide tab, on the strip's outer side (DOCK-039).
    pub auto_hide_tab_bar: LogicalPixels,
    /// The gap between neighboring auto-hide tabs (DOCK-040).
    pub auto_hide_tab_gap: LogicalPixels,
    /// How far an auto-hide tab's label baseline sits from the strip's inner edge (DOCK-039).
    pub auto_hide_label_baseline: LogicalPixels,
}
