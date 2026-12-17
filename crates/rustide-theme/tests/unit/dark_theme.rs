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

#[test]
fn dark_theme_when_called_should_set_editor_text_apart_from_its_surfaces() {
    // Act
    let theme = dark_theme();

    // Assert
    let colors = &theme.colors;
    assert!(colors.editor_text.brightness() > colors.line_number.brightness());
    assert!(colors.line_number_current.brightness() > colors.line_number.brightness());
    assert!(colors.line_number.brightness() > colors.indicator_margin.brightness());
    assert!(colors.caret.brightness() > colors.selection_fill.brightness());
    assert!(colors.outlining_glyph.brightness() > colors.outlining_line.brightness());
    assert!(colors.collapsed_box_border.brightness() > colors.collapsed_row_fill.brightness());
    assert!(colors.editor_bottom_bar_text.brightness() > colors.zoom_box_fill.brightness());
    assert!(colors.zoom_box_border.brightness() > colors.editor_bottom_bar.brightness());
}

#[test]
fn dark_theme_when_called_should_size_the_editor_margins_and_font_to_fit_a_line() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    let fonts = &theme.fonts;
    assert!(metrics.editor_indicator_margin > metrics.editor_change_mark_width);
    assert!(metrics.editor_outlining_margin > metrics.editor_text_inset);
    assert!(metrics.editor_guide_dash > metrics.editor_guide_gap);
    assert!(metrics.editor_bottom_bar_height > fonts.user_interface_size);
    assert!(fonts.editor_size > fonts.user_interface_size);
    assert!(metrics.editor_line_height > fonts.editor_size);
    assert!(metrics.editor_scroll_bar_width > metrics.editor_scroll_thumb_width);
    assert!(!fonts.editor_fallback_families.contains(&fonts.editor_family));
}

#[test]
fn dark_theme_when_called_should_set_the_active_document_tab_in_bold() {
    // Arrange
    let regular_weight = 400.0;

    // Act
    let theme = dark_theme();

    // Assert
    assert!(theme.fonts.active_document_tab_weight > regular_weight, "the active tab's title is bold (operator)");
}

#[test]
fn dark_theme_when_called_should_set_the_document_tab_list_apart_from_the_frame() {
    // Act
    let theme = dark_theme();

    // Assert
    let colors = &theme.colors;
    assert!(colors.document_tab_list_text.brightness() > colors.document_tab_list_border.brightness(), "THEMEDARK-064");
    assert!(colors.document_tab_list_border.brightness() > colors.document_tab_list_fill.brightness(), "THEMEDARK-064");
    assert!(colors.document_tab_list_fill.brightness() > colors.document_tab_list_shadow.brightness(), "THEMEDARK-064");
    assert!(colors.tab_strip_button_pressed_fill.brightness() > colors.document_tab_list_text.brightness(), "THEMEDARK-065: the pressed fill is near-white");
}

#[test]
fn dark_theme_when_called_should_size_the_document_tab_list_and_rows() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    assert!(metrics.document_tab_list_row_height > metrics.icon_size, "DOCWELL-030: a row holds its file type glyph");
    let glyph_end =
        metrics.document_tab_list_inset.get() + metrics.document_tab_stripe.get() + metrics.document_tab_list_glyph_gap.get() + metrics.icon_size.get();
    assert!(metrics.document_tab_list_name_left.get() > glyph_end, "DOCWELL-030: the names start after the glyph");
    assert!(metrics.document_tab_height > metrics.tab_strip_pressed_button, "DOCWELL-028: the pressed square fits in the strip");
    assert!(metrics.document_tab_row_gap < metrics.document_tab_line, "DOCWELL-035");
    assert!(metrics.document_tab_list_shadow > metrics.document_tab_row_gap);
}
