//! Unit tests for the Dark theme's values.

use crate::dark_theme::dark_theme;

#[test]
fn dark_theme_when_called_should_keep_text_lighter_than_the_surfaces_it_sits_on() {
    // Act
    let theme = dark_theme();

    // Assert
    let colors = &theme.colors;
    assert!(colors.text_primary.brightness() > colors.text_secondary.brightness());
    assert!(colors.text_secondary.brightness() > colors.text_dim.brightness());
    assert!(colors.text_dim.brightness() > colors.text_disabled.brightness());
    assert!(colors.text_disabled.brightness() > colors.menu_fill.brightness());
    assert!(colors.menu_fill.brightness() > colors.tool_window_background.brightness());
    assert!(colors.highlight_border.brightness() > colors.highlight_fill.brightness());
}

#[test]
fn dark_theme_when_called_should_share_one_background_between_frame_and_tool_windows() {
    // Act
    let theme = dark_theme();

    // Assert
    assert_eq!(theme.colors.frame_background, theme.colors.tool_window_background);
    assert_eq!(theme.name, "Dark");
}

#[test]
fn dark_theme_when_called_should_size_rows_to_fit_their_icons() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    assert!(metrics.tree_row_height > metrics.icon_size);
    assert!(metrics.menu_row_height > metrics.icon_size);
    assert!(metrics.menu_row_height > metrics.menu_item_highlight_height);
    assert!(metrics.tool_window_title_height > metrics.accent_line_height);
    assert!(metrics.side_pane_width_fraction > 0.0 && metrics.side_pane_width_fraction < 0.5);
}
