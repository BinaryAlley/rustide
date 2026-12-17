//! The [`ThemeColors`] type.

use crate::ThemeColor;

/// The colors of a theme, by the role they play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeColors {
    /// The main window's frame: the menu and toolbar rows, the gaps between panes, the auto-hide strips.
    pub frame_background: ThemeColor,
    /// A tool window's background: its title bar, toolbar and content.
    pub tool_window_background: ThemeColor,
    /// The border around a docked tool window pane and the document area.
    pub pane_border: ThemeColor,
    /// The accent: the active tool window's top line and the border of checked toolbar buttons.
    pub accent: ThemeColor,
    /// The grip dots in an active tool window's title bar and in the toolbar row.
    pub grip_dots: ThemeColor,
    /// Near-white text: titles, tree rows, highlighted menu labels.
    pub text_primary: ThemeColor,
    /// Light gray text: menu labels and shortcuts at rest, placeholders.
    pub text_secondary: ThemeColor,
    /// Dim text: inactive titles, auto-hide tabs.
    pub text_dim: ThemeColor,
    /// Disabled menu text.
    pub text_disabled: ThemeColor,
    /// Separators in toolbars, menus and between the menu strip and the Search button.
    pub separator: ThemeColor,
    /// The fill of a checked toolbar button.
    pub toolbar_checked_fill: ThemeColor,
    /// The search box's fill.
    pub search_box_fill: ThemeColor,
    /// The search box's border.
    pub search_box_border: ThemeColor,
    /// The fill of a highlighted row: a tree row with a context menu, a highlighted menu row or menu strip item.
    pub highlight_fill: ThemeColor,
    /// The border of a highlighted row.
    pub highlight_border: ThemeColor,
    /// The fill of menus and context menus.
    pub menu_fill: ThemeColor,
    /// The border of menus and context menus.
    pub menu_border: ThemeColor,
    /// The shadow on the right and bottom of menus, next to the border.
    pub menu_shadow: ThemeColor,
    /// The scroll bar track.
    pub scroll_bar_track: ThemeColor,
    /// The scroll bar thumb.
    pub scroll_bar_thumb: ThemeColor,
    /// The fill of the solution name badge.
    pub badge_fill: ThemeColor,
    /// The status bar's fill.
    pub status_bar_fill: ThemeColor,
    /// The status bar's text.
    pub status_bar_text: ThemeColor,
    /// The surface of the document area when it shows a document.
    pub editor_surface: ThemeColor,
    /// The bar of an auto-hidden tool window tab.
    pub auto_hide_bar: ThemeColor,
    /// The fill of a dock target (DOCK-013).
    pub dock_target_fill: ThemeColor,
    /// The border of a dock target.
    pub dock_target_border: ThemeColor,
    /// The window glyph inside a dock target.
    pub dock_target_glyph: ThemeColor,
    /// The fill of the plate behind the cross of dock targets.
    pub dock_plate_fill: ThemeColor,
    /// The border of the plate behind the cross of dock targets.
    pub dock_plate_border: ThemeColor,
    /// The fill of the drop preview: the accent color, partly transparent (DOCK-016).
    pub drop_preview_fill: ThemeColor,
    /// The border of the drop preview.
    pub drop_preview_border: ThemeColor,
}
