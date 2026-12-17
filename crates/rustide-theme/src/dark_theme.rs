//! The Dark theme's values, from the measurements in `specs/theme/dark.md`, `specs/shell/main-window.md`,
//! `specs/shell/menu-bar.md` and the Solution Explorer specs.

use crate::{LogicalPixels, Theme, ThemeColor, ThemeColors, ThemeFonts, ThemeMetrics};

/// Returns the Dark theme.
pub(crate) fn dark_theme() -> Theme {
    Theme {
        name: "Dark",
        colors: dark_colors(),
        metrics: dark_metrics(),
        fonts: ThemeFonts { user_interface_family: "Segoe UI", user_interface_size: LogicalPixels::new(12.0) },
    }
}

/// Returns the Dark theme's colors.
const fn dark_colors() -> ThemeColors {
    ThemeColors {
        frame_background: ThemeColor::rgb(0x1F, 0x1F, 0x1F),
        tool_window_background: ThemeColor::rgb(0x1F, 0x1F, 0x1F),
        pane_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        accent: ThemeColor::rgb(0x71, 0x60, 0xE8),
        grip_dots: ThemeColor::rgb(0x66, 0x66, 0x66),
        text_primary: ThemeColor::rgb(0xFA, 0xFA, 0xFA),
        text_secondary: ThemeColor::rgb(0xD6, 0xD6, 0xD6),
        text_dim: ThemeColor::rgb(0xB2, 0xB2, 0xB2),
        text_disabled: ThemeColor::rgb(0x5C, 0x5C, 0x5C),
        separator: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        toolbar_checked_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        search_box_fill: ThemeColor::rgb(0x38, 0x38, 0x38),
        search_box_border: ThemeColor::rgb(0x42, 0x42, 0x42),
        highlight_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        highlight_border: ThemeColor::rgb(0x70, 0x70, 0x70),
        menu_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        menu_border: ThemeColor::rgb(0x42, 0x42, 0x42),
        menu_shadow: ThemeColor::rgb(0x16, 0x16, 0x16),
        scroll_bar_track: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        scroll_bar_thumb: ThemeColor::rgb(0x4D, 0x4D, 0x4D),
        badge_fill: ThemeColor::rgb(0x42, 0x42, 0x42),
        status_bar_fill: ThemeColor::rgb(0x42, 0x42, 0x42),
        status_bar_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),
        editor_surface: ThemeColor::rgb(0x1E, 0x1E, 0x1E),
        auto_hide_bar: ThemeColor::rgb(0x38, 0x38, 0x38),
        dock_target_fill: ThemeColor::rgb(0x20, 0x20, 0x20),
        dock_target_border: ThemeColor::rgb(0x35, 0x35, 0x35),
        dock_target_glyph: ThemeColor::rgb(0xA0, 0xA0, 0xA0),
        dock_plate_fill: ThemeColor::rgb(0x1E, 0x1E, 0x1E),
        dock_plate_border: ThemeColor::rgb(0x33, 0x33, 0x33),
        drop_preview_fill: ThemeColor::rgba(0x71, 0x60, 0xE8, 0x60),
        drop_preview_border: ThemeColor::rgb(0x40, 0x40, 0x40),
    }
}

/// Returns the Dark theme's sizes.
const fn dark_metrics() -> ThemeMetrics {
    ThemeMetrics {
        menu_strip_height: LogicalPixels::new(34.0),
        menu_item_padding: LogicalPixels::new(10.0),
        menu_item_highlight_height: LogicalPixels::new(18.0),
        frame_margin: LogicalPixels::new(6.0),
        toolbar_row_height: LogicalPixels::new(24.0),
        toolbar_gap: LogicalPixels::new(13.0),
        splitter_width: LogicalPixels::new(6.0),
        side_pane_width_fraction: 0.23,
        auto_hide_strip: LogicalPixels::new(31.0),
        status_bar_height: LogicalPixels::new(24.0),
        tool_window_title_height: LogicalPixels::new(18.0),
        accent_line_height: LogicalPixels::new(2.0),
        tool_window_toolbar_height: LogicalPixels::new(31.0),
        toolbar_button_width: LogicalPixels::new(22.0),
        search_box_height: LogicalPixels::new(21.0),
        tree_row_height: LogicalPixels::new(19.0),
        tree_indent: LogicalPixels::new(18.0),
        icon_size: LogicalPixels::new(16.0),
        menu_row_height: LogicalPixels::new(22.0),
        menu_icon_column: LogicalPixels::new(30.0),
        menu_shortcut_gap: LogicalPixels::new(38.0),
        menu_trailing_space: LogicalPixels::new(20.0),
        menu_separator_height: LogicalPixels::new(5.0),
        menu_shadow: LogicalPixels::new(4.0),
        tab_strip_height: LogicalPixels::new(20.0),
        tab_padding: LogicalPixels::new(6.0),
        dock_target_size: LogicalPixels::new(32.0),
        dock_target_gap: LogicalPixels::new(4.0),
        dock_plate_margin: LogicalPixels::new(4.0),
        edge_target_inset: LogicalPixels::new(15.0),
        drop_preview_border: LogicalPixels::new(5.0),
        auto_hide_tab_bar: LogicalPixels::new(6.0),
        auto_hide_tab_gap: LogicalPixels::new(12.0),
        auto_hide_label_baseline: LogicalPixels::new(9.0),
    }
}

#[cfg(test)]
#[path = "../tests/unit/dark_theme.rs"]
mod tests;
