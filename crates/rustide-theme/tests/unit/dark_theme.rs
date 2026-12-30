//! Unit tests for the Dark theme's values.

use rustide_syntax::Classification;

use crate::{LogicalPixels, ThemeColor, ThemeColors, ThemeMetrics, dark_theme::dark_theme};

/// Plain code text (THEMEDARK-070).
const PLAIN_CODE_TEXT: ThemeColor = ThemeColor::rgb(0xDC, 0xDC, 0xDC);

/// A function that reads one color token from a theme's colors.
type ColorToken = fn(&ThemeColors) -> ThemeColor;

/// A function that reads one size token from a theme's metrics.
type SizeToken = fn(&ThemeMetrics) -> LogicalPixels;

/// Covers REFHINT-003.
#[test]
fn dark_theme_when_called_should_make_reference_hints_smaller_and_dimmer_than_code() {
    // Act
    let theme = dark_theme();

    // Assert
    let (metrics, fonts) = (&theme.metrics, &theme.fonts);
    assert!(metrics.editor_reference_hint_height < metrics.editor_line_height);
    assert!(fonts.reference_hint_size < fonts.editor_size && fonts.reference_hint_size < metrics.editor_reference_hint_height);
    assert!(theme.colors.reference_hint_text.brightness() < PLAIN_CODE_TEXT.brightness());
}

/// Covers REFHINT-053: the box with the references stands out from the text below it, and its pointer is within its width.
#[test]
fn dark_theme_when_called_should_make_the_list_of_references_stand_out_from_the_text() {
    // Act
    let theme = dark_theme();

    // Assert
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    assert!(colors.reference_list_fill.brightness() > colors.editor_surface.brightness());
    assert!(colors.reference_list_border.brightness() > colors.reference_list_fill.brightness());
    assert!(metrics.reference_list_offset > metrics.reference_list_pointer_height, "the pointer is within the box also below a short hint");
    assert!(metrics.reference_list_pointer_height.get() * 2.0 < metrics.reference_list_width.get());
}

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

/// Covers DOCK-019, DOCK-060, THEMEDARK-540 and THEMEDARK-541: a splitter darkens under the button, the line that follows the pointer
/// lets what lies below it show through, more so at the left, and the least size has room for the title bar.
#[test]
fn dark_theme_when_called_should_set_the_splitter_beside_a_window_slid_into_view_apart_while_it_is_used() {
    // Act
    let theme = dark_theme();

    // Assert
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let opacity = |color: ThemeColor| color.to_rgba() & 0xFF;
    assert!(colors.splitter_pressed.brightness() < colors.frame_background.brightness());
    assert!(opacity(colors.splitter_line) < 0xFF && opacity(colors.slid_out_left_splitter_line) < opacity(colors.splitter_line));
    assert!(metrics.slid_out_splitter_width < metrics.splitter_width);
    assert_eq!(metrics.slid_out_left_splitter_width, metrics.splitter_width);
    assert!(metrics.smallest_pane_size > metrics.slid_out_smallest_size);
    assert!(metrics.slid_out_smallest_size.get() > metrics.tool_window_title_height.get() + 2.0 * metrics.pane_border_width.get());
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

/// Covers OVERWRITE-021 and THEMEDARK-580: the wide caret is the thin one's color, with the character that it covers showing through.
#[test]
fn dark_theme_when_called_should_let_the_character_under_the_wide_caret_show_through() {
    // Act
    let colors = dark_theme().colors;

    // Assert
    assert_eq!(colors.overwrite_caret, colors.caret.faded(0x73));
    assert_ne!(colors.overwrite_caret, colors.caret);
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
    assert!(metrics.scroll_arrow_breadth > metrics.scroll_arrow_length && metrics.scroll_arrow_breadth < metrics.editor_scroll_bar_width, "EDITOR-036");
    assert!(metrics.scroll_arrow_length.get() > 0.0 && metrics.scroll_arrow_inset.get() > 0.0, "EDITOR-036");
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
    assert!(colors.tab_strip_button_glyph.brightness() > colors.frame_background.brightness(), "THEMEDARK-063: light gray on the frame");
    assert!(colors.tab_strip_button_pressed_glyph.brightness() < colors.tab_strip_button_pressed_fill.brightness(), "THEMEDARK-065: black when pressed");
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
    let cross_width = metrics.document_tab_list_cross_right.get() + metrics.icon_size.get() / 2.0;
    assert!(metrics.document_tab_list_cross_right.get() > metrics.icon_size.get() / 2.0, "DOCWELL-032: the cross is inside the frame");
    assert!(metrics.document_tab_list_trailing_space.get() > cross_width, "DOCWELL-032: the cross is not over the longest name");
    assert!(metrics.document_tab_height > metrics.tab_strip_pressed_button, "DOCWELL-028: the pressed square fits in the strip");
    assert!(metrics.tab_list_bar_width < metrics.tab_strip_pressed_button, "DOCWELL-015: the bar fits in the button");
    assert!(metrics.tab_list_bar_height < metrics.tab_list_bar_width, "THEMEDARK-063: the bar is flat");
    assert!(metrics.tab_list_bar_top.get() + metrics.tab_list_bar_height.get() < metrics.tab_strip_pressed_button.get() / 2.0, "DOCWELL-015: above the middle");
    assert!(metrics.document_tab_row_gap < metrics.document_tab_line, "DOCWELL-035");
    assert!(metrics.document_tab_list_shadow > metrics.document_tab_row_gap);
}

#[test]
fn dark_theme_when_called_should_draw_plain_editor_text_in_the_plain_code_text_color() {
    // Act
    let theme = dark_theme();

    // Assert
    assert_eq!(theme.colors.editor_text, PLAIN_CODE_TEXT, "THEMEDARK-070 is the exact value of THEMEDARK-050");
}

#[test]
fn dark_theme_when_called_should_color_each_classification_with_its_token() {
    // Arrange
    let cases = [
        ("THEMEDARK-066 keyword", Classification::KEYWORD, ThemeColor::rgb(0x56, 0x9C, 0xD6)),
        ("THEMEDARK-067 control keyword", Classification::KEYWORD_CONTROL, ThemeColor::rgb(0xD8, 0xA0, 0xDF)),
        ("THEMEDARK-068 operator", Classification::OPERATOR, ThemeColor::rgb(0xB4, 0xB4, 0xB4)),
        ("THEMEDARK-069 punctuation", Classification::PUNCTUATION, ThemeColor::rgb(0xDC, 0xDC, 0xDC)),
        ("THEMEDARK-072 number", Classification::NUMBER, ThemeColor::rgb(0xB5, 0xCE, 0xA8)),
        ("THEMEDARK-073 string", Classification::STRING, ThemeColor::rgb(0xD6, 0x9D, 0x85)),
        ("THEMEDARK-073 verbatim string", Classification::STRING_VERBATIM, ThemeColor::rgb(0xD6, 0x9D, 0x85)),
        ("THEMEDARK-074 string escape", Classification::STRING_ESCAPE, ThemeColor::rgb(0xFF, 0xD6, 0x8F)),
        ("THEMEDARK-075 comment", Classification::COMMENT, ThemeColor::rgb(0x57, 0xA6, 0x4A)),
        ("THEMEDARK-076 documentation comment", Classification::COMMENT_DOCUMENTATION, ThemeColor::rgb(0x60, 0x8B, 0x4E)),
        ("THEMEDARK-077 documentation comment attribute", Classification::COMMENT_DOCUMENTATION_ATTRIBUTE, ThemeColor::rgb(0xC8, 0xC8, 0xC8)),
        ("THEMEDARK-078 documentation comment CDATA content", Classification::COMMENT_DOCUMENTATION_CDATA, ThemeColor::rgb(0xE9, 0xD5, 0x85)),
        ("THEMEDARK-079 preprocessor keyword", Classification::PREPROCESSOR_KEYWORD, ThemeColor::rgb(0x9B, 0x9B, 0x9B)),
        ("THEMEDARK-080 inactive code", Classification::INACTIVE, ThemeColor::rgb(0x9B, 0x9B, 0x9B)),
        ("THEMEDARK-081 class name", Classification::TYPE_CLASS, ThemeColor::rgb(0x4E, 0xC9, 0xB0)),
        ("THEMEDARK-081 record class name", Classification::TYPE_RECORD, ThemeColor::rgb(0x4E, 0xC9, 0xB0)),
        ("THEMEDARK-081 delegate name", Classification::TYPE_DELEGATE, ThemeColor::rgb(0x4E, 0xC9, 0xB0)),
        ("THEMEDARK-082 struct name", Classification::TYPE_STRUCT, ThemeColor::rgb(0x86, 0xC6, 0x91)),
        ("THEMEDARK-082 record struct name", Classification::TYPE_RECORD_STRUCT, ThemeColor::rgb(0x86, 0xC6, 0x91)),
        ("THEMEDARK-083 interface name", Classification::TYPE_INTERFACE, ThemeColor::rgb(0xB8, 0xD7, 0xA3)),
        ("THEMEDARK-083 enum name", Classification::TYPE_ENUM, ThemeColor::rgb(0xB8, 0xD7, 0xA3)),
        ("THEMEDARK-083 type parameter name", Classification::TYPE_PARAMETER, ThemeColor::rgb(0xB8, 0xD7, 0xA3)),
        ("THEMEDARK-084 method name", Classification::METHOD, ThemeColor::rgb(0xDC, 0xDC, 0xAA)),
        ("THEMEDARK-084 extension method name", Classification::METHOD_EXTENSION, ThemeColor::rgb(0xDC, 0xDC, 0xAA)),
        ("THEMEDARK-084 user-defined operator use", Classification::OPERATOR_OVERLOADED, ThemeColor::rgb(0xDC, 0xDC, 0xAA)),
        ("THEMEDARK-085 local name", Classification::VARIABLE_LOCAL, ThemeColor::rgb(0x9C, 0xDC, 0xFE)),
        ("THEMEDARK-085 parameter name", Classification::VARIABLE_PARAMETER, ThemeColor::rgb(0x9C, 0xDC, 0xFE)),
        ("THEMEDARK-086 link", Classification::LINK, ThemeColor::rgb(0x56, 0x9C, 0xD6)),
        ("THEMEDARK-088 regular expression anchor and quantifier", Classification::REGEX_ANCHOR, ThemeColor::rgb(0xF9, 0x79, 0xAE)),
        ("THEMEDARK-089 regular expression character class and escape", Classification::REGEX_CHARACTER_CLASS, ThemeColor::rgb(0x2E, 0xAB, 0xFE)),
        ("THEMEDARK-090 regular expression group", Classification::REGEX_GROUP, ThemeColor::rgb(0x05, 0xC3, 0xBA)),
        ("THEMEDARK-091 JSON property name", Classification::JSON_PROPERTY_NAME, ThemeColor::rgb(0xDC, 0xDC, 0xAA)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, classification, expected) in cases {
        let color = theme.classification_styles.style_for(classification.name()).map(|style| style.color);
        assert_eq!(color, Some(expected), "case: {case}");
    }
}

/// Covers SYNTAX-040 and SYNTAX-058 and SYNTAX-063.
#[test]
fn dark_theme_when_called_should_draw_kinds_without_a_color_of_their_own_in_plain_code_text() {
    // Arrange
    let cases = [
        ("THEMEDARK-071 namespace name", Classification::NAMESPACE),
        ("THEMEDARK-071 field name", Classification::FIELD),
        ("THEMEDARK-071 property name", Classification::PROPERTY),
        ("THEMEDARK-071 event name", Classification::EVENT),
        ("THEMEDARK-071 constant name", Classification::CONSTANT),
        ("THEMEDARK-071 enum member name", Classification::ENUM_MEMBER),
        ("THEMEDARK-071 label name", Classification::LABEL),
        ("THEMEDARK-071 query range variable name", Classification::VARIABLE_RANGE),
        ("THEMEDARK-071 tuple element name", Classification::TUPLE_ELEMENT),
        ("THEMEDARK-070 preprocessor directive text", Classification::PREPROCESSOR_TEXT),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, classification) in cases {
        // No style of its own leaves the text in the editor's plain text color, which is the plain code text color too.
        let color = theme.classification_styles.style_for(classification.name()).map_or(theme.colors.editor_text, |style| style.color);
        assert_eq!(color, PLAIN_CODE_TEXT, "case: {case}");
    }
}

/// Covers SYNTAX-001 and SYNTAX-069.
#[test]
fn dark_theme_when_called_should_underline_links_only() {
    // Act
    let theme = dark_theme();

    // Assert
    for classification in Classification::WELL_KNOWN {
        let is_underlined = theme.classification_styles.style_for(classification.name()).is_some_and(|style| style.is_underlined);
        assert_eq!(is_underlined, classification == Classification::LINK, "case: {classification}");
    }
}

/// Covers COMPLETION-081, COMPLETION-083, COMPLETION-107, COMPLETION-108, COMPLETION-142, COMPLETION-143, COMPLETION-160, COMPLETION-161, COMPLETION-162 and
/// COMPLETION-163.
#[test]
fn dark_theme_when_called_should_color_the_completion_list_with_its_measured_values() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 32] = [
        ("THEMEDARK-092 list background", |colors| colors.completion_list_fill, ThemeColor::rgb(0x1F, 0x1F, 0x1F)),
        ("THEMEDARK-093 list border", |colors| colors.completion_list_border, ThemeColor::rgb(0x2E, 0x2E, 0x2E)),
        ("THEMEDARK-093 filter bar line", |colors| colors.completion_filter_bar_line, ThemeColor::rgb(0x2E, 0x2E, 0x2E)),
        ("THEMEDARK-093 expander separator", |colors| colors.completion_expander_separator, ThemeColor::rgb(0x2E, 0x2E, 0x2E)),
        ("THEMEDARK-093 typed-text line", |colors| colors.completion_typed_text_line, ThemeColor::rgb(0x2E, 0x2E, 0x2E)),
        ("THEMEDARK-094 selected row fill", |colors| colors.completion_selected_row_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-094 soft selection outline", |colors| colors.completion_soft_selection_outline, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-095 item text", |colors| colors.completion_item_text, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-095 secondary text", |colors| colors.completion_secondary_text, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-096 selected item text", |colors| colors.completion_selected_item_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-097 filter button on fill", |colors| colors.completion_filter_button_on_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-097 expander on fill", |colors| colors.completion_expander_on_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-097 filter button hover fill", |colors| colors.completion_filter_button_hover_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-099 description fill", |colors| colors.completion_description_fill, ThemeColor::rgb(0x42, 0x42, 0x42)),
        ("THEMEDARK-100 description border", |colors| colors.completion_description_border, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-101 description text", |colors| colors.completion_description_text, ThemeColor::rgb(0xF1, 0xF1, 0xF1)),
        ("THEMEDARK-790 parameter info fill", |colors| colors.parameter_info_fill, ThemeColor::rgb(0x42, 0x42, 0x42)),
        ("THEMEDARK-790 parameter info border", |colors| colors.parameter_info_border, ThemeColor::rgb(0x39, 0x39, 0x39)),
        ("THEMEDARK-790 parameter info text", |colors| colors.parameter_info_text, ThemeColor::rgb(0xF1, 0xF1, 0xF1)),
        ("THEMEDARK-600 rename box fill", |colors| colors.rename_box_fill, ThemeColor::rgb(0x1F, 0x1F, 0x1F)),
        ("THEMEDARK-600 rename box border", |colors| colors.rename_box_border, ThemeColor::rgb(0x39, 0x39, 0x39)),
        ("THEMEDARK-600 rename box field border", |colors| colors.rename_box_field_border, ThemeColor::rgb(0x7D, 0x7D, 0x7D)),
        ("THEMEDARK-600 rename box check box outline", |colors| colors.rename_box_check_box_outline, ThemeColor::rgb(0x66, 0x66, 0x66)),
        ("THEMEDARK-601 renamed start", |colors| colors.renamed_start, ThemeColor::rgb(0x81, 0xC1, 0xCD)),
        ("THEMEDARK-601 renamed start border", |colors| colors.renamed_start_border, ThemeColor::rgb(0x5E, 0x96, 0xAD)),
        ("THEMEDARK-601 renamed place", |colors| colors.renamed_place, ThemeColor::rgb(0x53, 0x5B, 0x57)),
        ("THEMEDARK-601 renamed start typing", |colors| colors.renamed_start_typing, ThemeColor::rgb(0xB6, 0xDC, 0xAC)),
        ("THEMEDARK-601 renamed place typing", |colors| colors.renamed_place_typing, ThemeColor::rgb(0xAC, 0xD2, 0xBF)),
        ("THEMEDARK-601 renamed text", |colors| colors.renamed_text, ThemeColor::rgb(0x01, 0x63, 0x01)),
        ("THEMEDARK-601 renamed invalid", |colors| colors.renamed_invalid, ThemeColor::rgb(0x2F, 0x2F, 0x2F)),
        ("THEMEDARK-601 renamed invalid border", |colors| colors.renamed_invalid_border, ThemeColor::rgb(0xFF, 0x00, 0x00)),
        ("THEMEDARK-601 renamed conflict border", |colors| colors.renamed_conflict_border, ThemeColor::rgb(0xFF, 0x00, 0x00)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
}

/// Covers COMPLETION-083, COMPLETION-108, COMPLETION-142 and COMPLETION-161.
#[test]
fn dark_theme_when_called_should_set_completion_text_and_glyphs_apart_from_the_list() {
    // Act
    let theme = dark_theme();

    // Assert
    let colors = &theme.colors;
    assert!(colors.completion_selected_item_text.brightness() > colors.completion_item_text.brightness(), "THEMEDARK-096 is brighter than THEMEDARK-095");
    assert!(
        colors.completion_item_text.brightness() > colors.completion_filter_button_dimmed.brightness(),
        "THEMEDARK-098: a dimmed glyph is darker than item text"
    );
    assert!(
        colors.completion_filter_button_dimmed.brightness() > colors.completion_list_fill.brightness(),
        "THEMEDARK-098: a dimmed glyph stays visible on the list"
    );
    assert!(colors.completion_selected_row_fill.brightness() > colors.completion_list_fill.brightness(), "THEMEDARK-094 stands out from THEMEDARK-092");
    assert!(colors.completion_description_fill.brightness() > colors.completion_list_fill.brightness(), "THEMEDARK-099 is brighter than THEMEDARK-092");
    assert!(colors.completion_description_text.brightness() > colors.completion_description_fill.brightness(), "THEMEDARK-101 on THEMEDARK-099");
}

/// Covers COMPLETION-081, COMPLETION-102, COMPLETION-103, COMPLETION-105, COMPLETION-106, COMPLETION-107, COMPLETION-142 and COMPLETION-160.
#[test]
fn dark_theme_when_called_should_size_the_completion_list_with_its_measured_values() {
    // Arrange
    let cases: [(&str, SizeToken, LogicalPixels); 46] = [
        ("COMPLETION-103 row height", |metrics| metrics.completion_row_height, LogicalPixels::new(20.0)),
        ("COMPLETION-107 border", |metrics| metrics.completion_border_width, LogicalPixels::new(1.0)),
        ("COMPLETION-105 icon column", |metrics| metrics.completion_icon_column_width, LogicalPixels::new(19.0)),
        ("COMPLETION-105 icon", |metrics| metrics.completion_icon_size, LogicalPixels::new(16.0)),
        ("COMPLETION-105 name start in the text area", |metrics| metrics.completion_text_inset, LogicalPixels::new(2.0)),
        ("COMPLETION-102 gap below the caret line box", |metrics| metrics.completion_gap_below_line, LogicalPixels::new(4.0)),
        ("COMPLETION-106 scroll bar", |metrics| metrics.completion_scroll_bar_width, LogicalPixels::new(18.0)),
        ("COMPLETION-106 scroll thumb", |metrics| metrics.completion_scroll_thumb_width, LogicalPixels::new(9.0)),
        ("COMPLETION-160 filter bar", |metrics| metrics.completion_filter_bar_height, LogicalPixels::new(28.0)),
        ("COMPLETION-160 filter button", |metrics| metrics.completion_filter_button_size, LogicalPixels::new(24.0)),
        ("COMPLETION-160 filter button pitch", |metrics| metrics.completion_filter_button_pitch, LogicalPixels::new(28.0)),
        ("COMPLETION-160 expander separator", |metrics| metrics.completion_expander_separator_width, LogicalPixels::new(2.0)),
        ("COMPLETION-081 typed-text line", |metrics| metrics.completion_typed_text_line_width, LogicalPixels::new(2.0)),
        ("COMPLETION-142 description padding left", |metrics| metrics.completion_description_padding_left, LogicalPixels::new(3.0)),
        ("COMPLETION-142 description padding top", |metrics| metrics.completion_description_padding_top, LogicalPixels::new(3.0)),
        ("COMPLETION-142 description padding right", |metrics| metrics.completion_description_padding_right, LogicalPixels::new(4.0)),
        ("COMPLETION-142 description line height", |metrics| metrics.completion_description_line_height, LogicalPixels::new(16.0)),
        ("THEMEDARK-333 symbol information text inset", |metrics| metrics.symbol_information_text_inset, LogicalPixels::new(12.0)),
        ("THEMEDARK-333 symbol information line inset", |metrics| metrics.symbol_information_line_inset, LogicalPixels::new(7.5)),
        ("THEMEDARK-333 symbol information line height", |metrics| metrics.symbol_information_line_height, LogicalPixels::new(15.0)),
        ("THEMEDARK-333 symbol information section gap", |metrics| metrics.symbol_information_section_gap, LogicalPixels::new(8.0)),
        ("THEMEDARK-333 symbol information maximum width", |metrics| metrics.symbol_information_maximum_width, LogicalPixels::new(1_250.0)),
        ("THEMEDARK-333 symbol information line gap", |metrics| metrics.symbol_information_line_gap, LogicalPixels::new(1.0)),
        ("PARAMINFO-005 parameter info line gap", |metrics| metrics.parameter_info_line_gap, LogicalPixels::new(5.0)),
        ("THEMEDARK-790 parameter info line height", |metrics| metrics.parameter_info_line_height, LogicalPixels::new(16.0)),
        ("THEMEDARK-790 parameter info text inset", |metrics| metrics.parameter_info_text_inset, LogicalPixels::new(4.0)),
        ("THEMEDARK-790 parameter info arrow size", |metrics| metrics.parameter_info_arrow_size, LogicalPixels::new(12.0)),
        ("THEMEDARK-790 parameter info arrow gap", |metrics| metrics.parameter_info_arrow_gap, LogicalPixels::new(4.0)),
        ("THEMEDARK-600 rename box border width", |metrics| metrics.rename_box_border_width, LogicalPixels::new(1.0)),
        ("THEMEDARK-600 rename box inset", |metrics| metrics.rename_box_inset, LogicalPixels::new(5.0)),
        ("THEMEDARK-600 rename box bottom inset", |metrics| metrics.rename_box_bottom_inset, LogicalPixels::new(3.0)),
        ("THEMEDARK-600 rename box field height", |metrics| metrics.rename_box_field_height, LogicalPixels::new(18.0)),
        ("THEMEDARK-600 rename box field width", |metrics| metrics.rename_box_field_minimum_width, LogicalPixels::new(168.0)),
        ("THEMEDARK-600 rename box field text inset", |metrics| metrics.rename_box_field_text_inset, LogicalPixels::new(2.0)),
        ("THEMEDARK-600 rename box row height", |metrics| metrics.rename_box_row_height, LogicalPixels::new(16.0)),
        ("THEMEDARK-600 rename box row gap", |metrics| metrics.rename_box_row_gap, LogicalPixels::new(3.0)),
        ("THEMEDARK-600 rename box keys gap", |metrics| metrics.rename_box_keys_gap, LogicalPixels::new(7.0)),
        ("THEMEDARK-600 rename box arrow width", |metrics| metrics.rename_box_arrow_width, LogicalPixels::new(20.0)),
        ("THEMEDARK-600 rename box check box size", |metrics| metrics.rename_box_check_box_size, LogicalPixels::new(14.0)),
        ("THEMEDARK-600 rename box check box label gap", |metrics| metrics.rename_box_check_box_label_gap, LogicalPixels::new(6.0)),
        ("THEMEDARK-600 rename box check row height", |metrics| metrics.rename_box_check_row_height, LogicalPixels::new(20.0)),
        ("THEMEDARK-600 rename box check rows gap", |metrics| metrics.rename_box_check_rows_gap, LogicalPixels::new(6.0)),
        ("THEMEDARK-600 rename box check rows keys gap", |metrics| metrics.rename_box_check_rows_keys_gap, LogicalPixels::new(2.0)),
        ("THEMEDARK-600 rename box mark size", |metrics| metrics.rename_box_mark_size, LogicalPixels::new(12.0)),
        ("THEMEDARK-600 rename box mark gap", |metrics| metrics.rename_box_mark_gap, LogicalPixels::new(4.0)),
        ("THEMEDARK-600 rename box line gap", |metrics| metrics.rename_box_line_gap, LogicalPixels::new(1.0)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, size_token, expected) in cases {
        assert_eq!(size_token(&theme.metrics), expected, "case: {case}");
    }
}

/// Covers COMPLETION-103.
#[test]
fn dark_theme_when_called_should_show_eight_and_a_half_completion_rows_before_scrolling() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    let row_height = metrics.completion_row_height.get();
    let rows_max_height = metrics.completion_rows_max_height.get();
    assert!(rows_max_height > 8.0 * row_height, "COMPLETION-103: more than eight rows show");
    assert!(rows_max_height < 9.0 * row_height, "COMPLETION-103: fewer than nine rows show");
}

/// Covers COMPLETION-101, COMPLETION-105, COMPLETION-106 and COMPLETION-160.
#[test]
fn dark_theme_when_called_should_fit_the_completion_list_parts_inside_each_other() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    assert!(metrics.completion_icon_column_width > metrics.completion_icon_size, "COMPLETION-105: the icon fits its column");
    assert!(metrics.completion_row_height > metrics.completion_icon_size, "COMPLETION-105: the icon fits its row");
    assert!(metrics.completion_scroll_bar_width > metrics.completion_scroll_thumb_width, "COMPLETION-106: the thumb fits its track");
    assert!(metrics.completion_filter_bar_height > metrics.completion_filter_button_size, "COMPLETION-160: a button fits the bar");
    assert!(metrics.completion_filter_button_pitch > metrics.completion_filter_button_size, "COMPLETION-160: buttons do not touch");
    let name_start = metrics.completion_border_width.get() + metrics.completion_icon_column_width.get() + metrics.completion_text_inset.get();
    assert!((name_start - 22.0).abs() < f32::EPSILON, "COMPLETION-101: names start 22 px right of the list's outer edge, not {name_start}");
}

/// Covers EDITOR-121, QUESTION-030 and QUESTION-031.
#[test]
fn dark_theme_when_called_should_fit_the_question_list_and_buttons_inside_the_dialog() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    let content_width = metrics.question_minimum_width.get() - 2.0 * metrics.dialog_content_inset.get();
    let buttons_width = 3.0 * metrics.dialog_button_width.get() + 2.0 * metrics.dialog_button_gap.get();
    assert!(buttons_width < content_width, "EDITOR-121: the three buttons end at the list box's right edge, inside the dialog");
    let height = [
        metrics.dialog_title_bar_height,
        metrics.dialog_question_top,
        metrics.dialog_question_line_height,
        metrics.dialog_list_gap,
        metrics.question_list_height,
        metrics.dialog_button_top,
        metrics.dialog_button_height,
        metrics.dialog_button_bottom,
    ];
    let height: f32 = height.into_iter().map(LogicalPixels::get).sum();
    assert!((height - 292.0).abs() < f32::EPSILON, "EDITOR-121: with one line of text and a list the dialog has the captured height, not {height}");
    assert!(metrics.dialog_button_top.get() > 0.0, "EDITOR-121: the buttons sit below the list box");
    assert!(metrics.question_maximum_width > metrics.question_minimum_width, "QUESTION-030: the dialog can grow");
    assert!(metrics.question_detail_gap.get() > 0.0, "QUESTION-013: the dimmer text does not touch the item's text");
    assert!(metrics.dialog_list_text_inset < metrics.dialog_content_inset);
}

/// Covers QUESTION-072, NUGET-033 and NUGET-034: the dialogs with a size of their own hold their buttons, and more of a list than the usual ones.
#[test]
fn dark_theme_when_called_should_fit_buttons_and_a_long_list_into_the_dialogs_of_packages() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    let buttons_width = 2.0_f32.mul_add(metrics.question_wide_button_width.get(), metrics.question_wide_button_gap.get());
    for (width, height) in
        [(metrics.packages_preview_width, metrics.packages_preview_height), (metrics.packages_licenses_width, metrics.packages_licenses_height)]
    {
        assert!(buttons_width < 2.0_f32.mul_add(-metrics.dialog_content_inset.get(), width.get()));
        assert!(height.get() > 2.0 * metrics.question_list_height.get());
    }
    assert!(metrics.question_heading_size > theme.fonts.user_interface_size && metrics.question_heading_size < metrics.tree_row_height);
}

/// Covers GITBASE-043: the dialog for the name and e-mail address holds its fields, choices and buttons.
#[test]
fn dark_theme_when_called_should_size_the_identity_dialog_for_its_fields_choices_and_buttons() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    let content_width = metrics.identity_dialog_width.get() - 2.0 * metrics.dialog_content_inset.get();
    let buttons_width = 2.0 * metrics.dialog_button_width.get() + metrics.dialog_button_gap.get();
    assert!(buttons_width < content_width, "GITBASE-043: Save and Commit and Cancel fit in one row");
    assert!(metrics.dialog_radio_size < metrics.dialog_question_line_height, "GITBASE-043: a choice's round button fits its row");
    assert!(metrics.dialog_radio_size < metrics.dialog_text_box_height);
}

#[test]
fn dark_theme_when_called_should_set_the_dialog_text_and_default_button_apart_from_the_dialog() {
    // Act
    let theme = dark_theme();

    // Assert
    let colors = &theme.colors;
    assert!(colors.text_primary.brightness() > colors.dialog_default_button_border.brightness(), "EDITOR-121: near-white text");
    assert!(colors.dialog_default_button_border.brightness() > colors.dialog_button_fill.brightness(), "EDITOR-121: the light border of the default button");
    assert!(colors.dialog_button_fill.brightness() > colors.dialog_default_button_fill.brightness(), "EDITOR-121");
    assert!(colors.dialog_default_button_fill.brightness() > colors.dialog_fill.brightness(), "EDITOR-121: the buttons stand out from the body");
    assert_eq!(colors.dialog_accent_button_fill, ThemeColor::rgb(0x40, 0x35, 0x82), "BREAKPOINT-090: a button in the accent color");
    assert!(colors.dialog_list_border.brightness() > colors.dialog_fill.brightness(), "EDITOR-121: the list box's border shows");
    assert_eq!(colors.focus_outline, ThemeColor::rgb(0x99, 0x99, 0x99), "THEMEDARK-245: the outline of the focused control");
    assert_eq!(colors.text_secondary, ThemeColor::rgb(0xD6, 0xD6, 0xD6), "THEMEDARK-243: the dimmer text");
    assert!(colors.text_secondary.brightness() < colors.text_primary.brightness(), "QUESTION-013: it is dimmer than the item's text");
}

/// Covers THEMEDARK-108, THEMEDARK-109, NOTDONE-001 and NOTDONE-003.
#[test]
fn dark_theme_when_called_should_mark_what_is_not_implemented_in_red() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 2] = [
        ("THEMEDARK-108 not-implemented text", |colors| colors.not_implemented_text, ThemeColor::rgb(0xF2, 0x5C, 0x5C)),
        ("THEMEDARK-109 not-implemented icon wash, 55% of 255 is 140", |colors| colors.not_implemented_icon_wash, ThemeColor::rgba(0xF2, 0x5C, 0x5C, 0x8C)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
}

#[test]
fn dark_theme_when_called_should_color_the_matches_of_a_search_with_their_measured_values() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 26] = [
        ("THEMEDARK-329 symbol definition", |colors| colors.symbol_definition, ThemeColor::rgb(0x40, 0x6F, 0x11)),
        ("THEMEDARK-329 symbol definition border", |colors| colors.symbol_definition_border, ThemeColor::rgb(0x7C, 0x97, 0x61)),
        ("THEMEDARK-330 symbol reference", |colors| colors.symbol_reference, ThemeColor::rgb(0x11, 0x3D, 0x6F)),
        ("THEMEDARK-330 symbol reference border", |colors| colors.symbol_reference_border, ThemeColor::rgb(0x53, 0x72, 0x94)),
        ("THEMEDARK-331 selected text match", |colors| colors.selected_text_match, ThemeColor::rgba(0x3D, 0x3D, 0x3D, 0xCC)),
        ("THEMEDARK-332 selected text match scroll bar", |colors| colors.selected_text_match_scroll_bar, ThemeColor::rgb(0xB2, 0xB2, 0xB2)),
        ("THEMEDARK-324 mark behind a match, 80% of 255 is 204", |colors| colors.find_match, ThemeColor::rgba(0x77, 0x38, 0x00, 0xCC)),
        ("THEMEDARK-325 mark in the scroll bar", |colors| colors.find_match_scroll_bar, ThemeColor::rgb(0x77, 0x38, 0x00)),
        ("THEMEDARK-326 the match that is selected", |colors| colors.find_match_selected, ThemeColor::rgb(0x26, 0x4F, 0x78)),
        ("THEMEDARK-328 the area that a search is limited to, 80% of 255 is 204", |colors| colors.searched_area, ThemeColor::rgba(0x0F, 0x20, 0x2D, 0xCC)),
        ("THEMEDARK-328 its border", |colors| colors.searched_area_border, ThemeColor::rgb(0x81, 0x85, 0x8D)),
        ("THEMEDARK-327 the border of a search text that finds nothing", |colors| colors.find_box_wrong_border, ThemeColor::rgb(0xFF, 0x99, 0xA4)),
        ("THEMEDARK-320 find_box_fill", |colors| colors.find_box_fill, ThemeColor::rgb(0x2E, 0x2E, 0x2E)),
        ("THEMEDARK-320 find_box_border", |colors| colors.find_box_border, ThemeColor::rgb(0x42, 0x42, 0x42)),
        ("THEMEDARK-320 find_box_focus_line", |colors| colors.find_box_focus_line, ThemeColor::rgb(0x71, 0x60, 0xE8)),
        ("THEMEDARK-320, THEMEDARK-327 find_box_glyph", |colors| colors.find_box_glyph, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-320 find_box_hover_fill", |colors| colors.find_box_hover_fill, ThemeColor::rgb(0x33, 0x33, 0x33)),
        ("THEMEDARK-321 find_box_option_frame", |colors| colors.find_box_option_frame, ThemeColor::rgb(0x70, 0x70, 0x70)),
        ("THEMEDARK-322 find_box_text_fill", |colors| colors.find_box_text_fill, ThemeColor::rgb(0x1F, 0x1F, 0x1F)),
        ("THEMEDARK-322 find_box_text_open_fill", |colors| colors.find_box_text_open_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-322 find_box_text", |colors| colors.find_box_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("measured find_box_heading", |colors| colors.find_box_heading, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-323 find_box_place_open_fill", |colors| colors.find_box_place_open_fill, ThemeColor::rgb(0x33, 0x33, 0x33)),
        ("THEMEDARK-323 find_box_place_open_arrow_fill", |colors| colors.find_box_place_open_arrow_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-323 find_box_place_list_border", |colors| colors.find_box_place_list_border, ThemeColor::rgb(0x70, 0x70, 0x70)),
        ("THEMEDARK-323 find_box_chosen_place_fill", |colors| colors.find_box_chosen_place_fill, ThemeColor::rgb(0x1A, 0x1A, 0x1A)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
}

/// Covers GITLINK-040.
#[test]
fn dark_theme_when_called_should_draw_the_margin_with_notes_with_its_measured_values() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 3] = [
        ("every other note", |colors| colors.notes_margin_fill, ThemeColor::rgb(0x38, 0x38, 0x38)),
        ("the notes between", |colors| colors.notes_margin_other_fill, ThemeColor::rgb(0x25, 0x25, 0x26)),
        ("the note beside the caret", |colors| colors.notes_margin_caret_fill, ThemeColor::rgb(0x00, 0x7A, 0xCC)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
    assert_eq!(theme.metrics.editor_notes_margin, LogicalPixels::new(200.0));
}

/// Covers PEEK-004, PEEK-005, PEEK-008, PEEK-009 and PEEK-010.
#[test]
fn dark_theme_when_called_should_draw_the_peek_view_with_its_measured_values() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 7] = [
        ("THEMEDARK-400 embedded editor surface", |colors| colors.embedded_editor_surface, ThemeColor::rgb(0x00, 0x1F, 0x33)),
        ("THEMEDARK-401 embedded editor frame", |colors| colors.embedded_editor_frame, ThemeColor::rgb(0x00, 0x7A, 0xCC)),
        ("THEMEDARK-402 peek tab fill", |colors| colors.peek_tab_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-402 peek tab text", |colors| colors.peek_tab_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-403 peek dot", |colors| colors.peek_dot, ThemeColor::rgb(0x66, 0x66, 0x66)),
        ("THEMEDARK-403 peek dot of the definition shown", |colors| colors.peek_current_dot, ThemeColor::rgb(0x00, 0x7A, 0xCC)),
        ("THEMEDARK-404 peek definition bar", |colors| colors.peek_definition_bar, ThemeColor::rgb(0x33, 0x99, 0xFF)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
    let metrics = &theme.metrics;
    assert!(metrics.peek_view_height.get() > 10.0 * metrics.editor_line_height.get(), "THEMEDARK-405: the view shows many lines");
    assert!(metrics.peek_strip_height > metrics.editor_line_height && metrics.peek_strip_height < metrics.peek_view_height, "THEMEDARK-402");
    assert!(metrics.peek_definition_bar_width <= metrics.editor_change_mark_width, "THEMEDARK-404: the bar fits the change mark column");
    assert!(metrics.peek_dot_ring < metrics.peek_dot_size && metrics.peek_dot_gap < metrics.peek_dot_size, "THEMEDARK-403");
    assert!(metrics.peek_dots_right > metrics.peek_tab_text_inset && metrics.embedded_editor_frame < metrics.peek_strip_height, "THEMEDARK-401, THEMEDARK-402");
}

/// Covers STICKY-010 and THEMEDARK-560: the line below the sticky lines is thin and stands out from the background of the editor and of the peek view.
#[test]
fn dark_theme_when_called_should_draw_a_thin_line_below_the_sticky_lines() {
    // Act
    let theme = dark_theme();

    // Assert
    assert_eq!(theme.colors.sticky_lines_border, ThemeColor::rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-560");
    assert_ne!(theme.colors.sticky_lines_border, theme.colors.editor_surface);
    assert_ne!(theme.colors.sticky_lines_border, theme.colors.embedded_editor_surface);
    assert!(theme.metrics.sticky_lines_border.get() > 0.0 && theme.metrics.sticky_lines_border < theme.metrics.editor_line_height, "THEMEDARK-560");
}

/// Covers BREAKPOINT-030, BREAKPOINT-090 and BREAKPOINT-092.
#[test]
fn dark_theme_when_called_should_draw_the_box_breakpoint_settings_with_its_measured_values() {
    // Act
    let theme = dark_theme();

    // Assert
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    assert_eq!(colors.breakpoint_box_focused_fill, ThemeColor::rgb(0x00, 0x1F, 0x33), "THEMEDARK-310: with the keyboard");
    assert_eq!(colors.breakpoint_box_fill, ThemeColor::rgb(0x25, 0x25, 0x25), "THEMEDARK-310: without it");
    let rows = [metrics.breakpoint_box_row_height, metrics.breakpoint_box_add_row_height, metrics.breakpoint_box_check_row_height];
    assert!(rows.is_sorted(), "THEMEDARK-680: {rows:?}");
    assert!(metrics.breakpoint_box_button_height > metrics.breakpoint_box_row_height, "THEMEDARK-682");
    assert!(metrics.breakpoint_box_button_width > metrics.breakpoint_box_button_height, "THEMEDARK-682");
    assert!(
        metrics.breakpoint_box_bottom > metrics.breakpoint_box_top && metrics.breakpoint_box_button_top > metrics.breakpoint_box_actions_top,
        "THEMEDARK-680"
    );
    assert!(
        metrics.breakpoint_box_list_inset > metrics.breakpoint_box_inset && metrics.breakpoint_box_awaited_gap > metrics.breakpoint_box_gap,
        "THEMEDARK-681"
    );
    let widths =
        [metrics.breakpoint_box_comparison_width, metrics.breakpoint_box_kind_width, metrics.breakpoint_box_awaited_width, metrics.breakpoint_box_text_width];
    assert!(widths.is_sorted(), "THEMEDARK-681: {widths:?}");
}

/// Covers DEBUGRUN-002, DEBUGRUN-040 and DEBUGRUN-041.
#[test]
fn dark_theme_when_called_should_mark_a_debugging_session_with_its_measured_values() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 10] = [
        ("THEMEDARK-620 time after the next statement", |colors| colors.line_note_text, ThemeColor::rgb(0x96, 0x96, 0x96)),
        ("THEMEDARK-760 fill of the exception window", |colors| colors.note_window_fill, ThemeColor::rgb(0x1F, 0x1F, 0x1F)),
        ("THEMEDARK-760 border of the exception window", |colors| colors.note_window_border, ThemeColor::rgb(0x70, 0x70, 0x70)),
        ("THEMEDARK-308 status bar during a debugging session", |colors| colors.status_bar_debugging_fill, ThemeColor::rgb(0x86, 0x1B, 0x2D)),
        ("THEMEDARK-312 next statement", |colors| colors.next_statement_fill, ThemeColor::rgb(0xC5, 0xC8, 0x70)),
        ("THEMEDARK-723 next statement elsewhere", |colors| colors.next_statement_elsewhere_fill, ThemeColor::rgb(0xAF, 0xA3, 0x80)),
        ("THEMEDARK-312 text of the next statement", |colors| colors.next_statement_text, ThemeColor::rgb(0x00, 0x00, 0x00)),
        ("THEMEDARK-312 call of another frame", |colors| colors.other_call_fill, ThemeColor::rgb(0x4E, 0x4E, 0x4E)),
        ("THEMEDARK-720 call of the current frame", |colors| colors.current_call_fill, ThemeColor::rgb(0x71, 0x92, 0x8E)),
        ("THEMEDARK-720 text of that call", |colors| colors.current_call_text, ThemeColor::rgb(0x00, 0x00, 0x00)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
    assert_ne!(theme.colors.status_bar_debugging_fill, theme.colors.status_bar_fill, "DEBUGRUN-002: a session shows in the status bar");
    assert!(theme.fonts.line_note_size < theme.fonts.editor_size, "THEMEDARK-620: the time is smaller than code");
    assert!(theme.metrics.editor_line_note_gap.get() > 0.0, "THEMEDARK-620: the time does not touch the code");
    let metrics = &theme.metrics;
    assert!(metrics.mark_note_gap.get() > 0.0 && metrics.mark_note_tip_height.get() > 0.0, "THEMEDARK-761: the round mark touches neither code nor window");
    assert!(metrics.exception_window_width > metrics.exception_window_minimum_width, "THEMEDARK-760: the window can be made smaller");
}

/// Covers CONTAINERS-003, CONTAINERS-004 and CONTAINERS-046.
#[test]
fn dark_theme_when_called_should_draw_the_containers_window_with_its_measured_values() {
    // Arrange
    let widths: [(&str, SizeToken); 7] = [
        ("THEMEDARK-504 name", |metrics| metrics.containers_name_column_width),
        ("THEMEDARK-505 port", |metrics| metrics.containers_port_column_width),
        ("THEMEDARK-506 volume type", |metrics| metrics.containers_volume_type_column_width),
        ("THEMEDARK-506 volume path", |metrics| metrics.containers_volume_path_column_width),
        ("THEMEDARK-506 volume permissions", |metrics| metrics.containers_volume_permissions_column_width),
        ("THEMEDARK-507 layer number", |metrics| metrics.containers_layer_number_column_width),
        ("THEMEDARK-507 layer size", |metrics| metrics.containers_layer_size_column_width),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    assert_eq!(colors.tool_window_tab_frame, ThemeColor::rgb(0x99, 0x99, 0x99), "THEMEDARK-501");
    assert!(colors.tool_window_tab_frame.brightness() > colors.pane_border.brightness(), "THEMEDARK-501: the frame stands out from the pane's lines");
    assert!(colors.text_primary.brightness() > colors.text_dim.brightness(), "THEMEDARK-503: the selected tab's text is the brighter one");
    assert!(metrics.containers_list_pane_width.get() > 10.0 * metrics.tree_row_height.get(), "THEMEDARK-500: the pane has room for names");
    assert!(metrics.tool_window_tab_height > metrics.tree_row_height, "THEMEDARK-502: a tab is higher than a row");
    assert!(metrics.tool_window_tab_text_inset.get() > 0.0 && metrics.tool_window_tab_text_inset < metrics.tool_window_tab_height, "THEMEDARK-502");
    for (case, width) in widths {
        assert!(width(metrics) > metrics.list_cell_inset, "case: {case}");
    }
    assert!(metrics.containers_volume_path_column_width > metrics.containers_volume_type_column_width, "THEMEDARK-506: paths are longer than types");
    assert!(metrics.containers_layer_number_column_width < metrics.containers_layer_size_column_width, "THEMEDARK-507");
}

/// Covers SESEARCH-006, SESEARCH-007, SESEARCH-011, SESEARCH-012, SESEARCH-014, SESEARCH-043, SESEARCH-046 and SESEARCH-068.
#[test]
fn dark_theme_when_called_should_color_the_solution_explorer_toolbar_and_search_with_their_measured_values() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 25] = [
        ("THEMEDARK-007 checked button", |colors| colors.toolbar_checked_fill, ThemeColor::rgb(0x2E, 0x2E, 0x2E)),
        ("THEMEDARK-124 pressed button", |colors| colors.toolbar_pressed_fill, ThemeColor::rgb(0x2E, 0x2E, 0x2E)),
        ("THEMEDARK-125 checked button under the pointer", |colors| colors.toolbar_checked_hover_fill, ThemeColor::rgb(0x33, 0x33, 0x33)),
        ("THEMEDARK-011 box fill, empty and at rest", |colors| colors.search_box_fill, ThemeColor::rgb(0x38, 0x38, 0x38)),
        ("THEMEDARK-012 box border", |colors| colors.search_box_border, ThemeColor::rgb(0x42, 0x42, 0x42)),
        ("THEMEDARK-013 placeholder", |colors| colors.text_secondary, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-114 focused box fill", |colors| colors.search_box_focused_fill, ThemeColor::rgb(0x1F, 0x1F, 0x1F)),
        ("THEMEDARK-114 focused box border", |colors| colors.search_box_focused_border, ThemeColor::rgb(0x99, 0x99, 0x99)),
        ("THEMEDARK-114 fill of a box with text, not focused", |colors| colors.search_box_with_text_fill, ThemeColor::rgb(0x1F, 0x1F, 0x1F)),
        ("THEMEDARK-115 box fill under the pointer", |colors| colors.search_box_hover_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-116 typed text", |colors| colors.search_box_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-116 caret", |colors| colors.search_box_caret, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-116 selected text's fill", |colors| colors.search_box_selection_fill, ThemeColor::rgb(0x00, 0x6C, 0xBE)),
        ("THEMEDARK-118 match highlight", |colors| colors.search_match_fill, ThemeColor::rgb(0x00, 0x6C, 0xBE)),
        ("THEMEDARK-119 option list heading", |colors| colors.search_option_heading, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-119 option label", |colors| colors.search_option_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-119 highlighted option's fill", |colors| colors.highlight_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-119 highlighted option's border", |colors| colors.highlight_border, ThemeColor::rgb(0x70, 0x70, 0x70)),
        ("THEMEDARK-120 check box fill", |colors| colors.check_box_fill, ThemeColor::rgb(0xFF, 0xFF, 0xFF)),
        ("THEMEDARK-120 check box border", |colors| colors.check_box_border, ThemeColor::rgb(0x70, 0x70, 0x70)),
        ("THEMEDARK-120 check box fill under the pointer", |colors| colors.check_box_hover_fill, ThemeColor::rgb(0xF3, 0xF9, 0xFF)),
        ("THEMEDARK-120 check box border under the pointer", |colors| colors.check_box_hover_border, ThemeColor::rgb(0x55, 0x93, 0xFF)),
        ("THEMEDARK-121 progress line", |colors| colors.accent, ThemeColor::rgb(0x71, 0x60, 0xE8)),
        ("THEMEDARK-122 selected row without the focus", |colors| colors.unfocused_selection_fill, ThemeColor::rgb(0x38, 0x38, 0x38)),
        ("THEMEDARK-281 row that a dragged item would be dropped on", |colors| colors.drop_target_fill, ThemeColor::rgb(0x40, 0x35, 0x82)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
}

/// Covers NEWPROJ-003, NEWPROJ-012, NEWPROJ-017 and NEWPROJ-027.
#[test]
fn dark_theme_when_called_should_color_the_dialog_for_new_projects_with_its_measured_values() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 5] = [
        ("wrong box", |colors| colors.project_dialog_wrong_box, ThemeColor::rgb(0xFF, 0x99, 0xA4)),
        ("fill of the dialog", |colors| colors.wide_dialog_fill, ThemeColor::rgb(0x1F, 0x1F, 0x1F)),
        ("fill of the list", |colors| colors.card_list_fill, ThemeColor::rgb(0x24, 0x24, 0x24)),
        ("selected row without the focus", |colors| colors.card_unfocused_selection_fill, ThemeColor::rgb(0x2E, 0x2E, 0x2E)),
        ("fill of a label", |colors| colors.card_label_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
}

/// Covers NEWPROJ-003 and NEWPROJ-012: what lies in the dialog and in a row has room there.
#[test]
fn dark_theme_when_called_should_give_the_dialog_for_new_projects_room_for_its_parts() {
    // Arrange, Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    assert!(metrics.project_dialog_minimum_width < metrics.project_dialog_width);
    assert!(metrics.project_dialog_minimum_height < metrics.project_dialog_height);
    assert!(metrics.project_dialog_side_width < metrics.project_dialog_minimum_width);
    assert!(metrics.project_kind_row_height < metrics.project_kind_tall_row_height);
    assert!(metrics.project_kind_picture_left < metrics.project_kind_text_left);
    assert!(metrics.project_kind_label_height < metrics.project_kind_row_height);
    assert!(theme.fonts.dialog_heading_size > theme.fonts.user_interface_size);
    assert!(theme.fonts.dialog_heading_size > theme.fonts.dialog_subheading_size && theme.fonts.dialog_subheading_size > theme.fonts.user_interface_size);
    let widest = [metrics.project_dialog_box_width, metrics.project_dialog_browse_gap, metrics.project_dialog_browse_width, metrics.project_dialog_margin];
    assert!(widest.map(LogicalPixels::get).iter().sum::<f32>() < metrics.project_dialog_minimum_width.get());
}

/// Covers OPTIONS-010, THEMEDARK-206, THEMEDARK-240 to THEMEDARK-243 and THEMEDARK-245. Only the two borders and the check boxes are values of their own.
#[test]
fn dark_theme_when_called_should_color_the_options_window_with_its_specified_values() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 10] = [
        ("THEMEDARK-240 grip", |colors| colors.grip_dots, ThemeColor::rgb(0x66, 0x66, 0x66)),
        ("THEMEDARK-206 check box outline in a dialog", |colors| colors.dialog_check_box_outline, ThemeColor::rgb(0x70, 0x70, 0x70)),
        ("THEMEDARK-206 check box mark in a dialog", |colors| colors.dialog_check_box_mark, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-241 fill of the tree", |colors| colors.dialog_fill, ThemeColor::rgb(0x24, 0x24, 0x24)),
        ("THEMEDARK-241 border of the tree", |colors| colors.options_tree_border, ThemeColor::rgb(0x6A, 0x6A, 0x75)),
        ("THEMEDARK-241 names", |colors| colors.text_primary, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
        ("THEMEDARK-242 frame of a group", |colors| colors.options_group_border, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-242 disabled label", |colors| colors.text_disabled, ThemeColor::rgb(0x5C, 0x5C, 0x5C)),
        ("THEMEDARK-243 description", |colors| colors.text_secondary, ThemeColor::rgb(0xD6, 0xD6, 0xD6)),
        ("THEMEDARK-245 outline of the focused control", |colors| colors.focus_outline, ThemeColor::rgb(0x99, 0x99, 0x99)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
}

/// Covers DOCWELL-013, DOCWELL-040, THEMEDARK-182 and THEMEDARK-290.
#[test]
fn dark_theme_when_called_should_give_document_tabs_their_colors() {
    // Arrange
    let cases: [(&str, ColorToken, ThemeColor); 16] = [
        ("THEMEDARK-290 Lavender", |colors| colors.document_tab_lavender, ThemeColor::rgb(0x91, 0x83, 0xEE)),
        ("THEMEDARK-290 Gold", |colors| colors.document_tab_gold, ThemeColor::rgb(0xD0, 0xB1, 0x32)),
        ("THEMEDARK-290 Cyan", |colors| colors.document_tab_cyan, ThemeColor::rgb(0x31, 0xB0, 0xCD)),
        ("THEMEDARK-290 Burgundy", |colors| colors.document_tab_burgundy, ThemeColor::rgb(0xCE, 0x64, 0x69)),
        ("THEMEDARK-290 Green", |colors| colors.document_tab_green, ThemeColor::rgb(0x6B, 0xA0, 0x2B)),
        ("THEMEDARK-290 Brown", |colors| colors.document_tab_brown, ThemeColor::rgb(0xBC, 0x8F, 0x6F)),
        ("THEMEDARK-290 Royal Blue", |colors| colors.document_tab_royal_blue, ThemeColor::rgb(0x5B, 0xB2, 0xFA)),
        ("THEMEDARK-290 Pumpkin", |colors| colors.document_tab_pumpkin, ThemeColor::rgb(0xD6, 0x75, 0x40)),
        ("THEMEDARK-290 Gray", |colors| colors.document_tab_gray, ThemeColor::rgb(0xBD, 0xBD, 0xBD)),
        ("THEMEDARK-290 Volt", |colors| colors.document_tab_volt, ThemeColor::rgb(0xCA, 0xCD, 0x38)),
        ("THEMEDARK-290 Teal", |colors| colors.document_tab_teal, ThemeColor::rgb(0x2A, 0xA0, 0xA4)),
        ("THEMEDARK-290 Magenta", |colors| colors.document_tab_magenta, ThemeColor::rgb(0xD9, 0x57, 0xA7)),
        ("THEMEDARK-290 Pink", |colors| colors.document_tab_pink, ThemeColor::rgb(0xE0, 0xA2, 0xA4)),
        ("THEMEDARK-182 lines of the active tab without a color", |colors| colors.accent, ThemeColor::rgb(0x71, 0x60, 0xE8)),
        ("THEMEDARK-182 its fill", |colors| colors.document_tab_uncolored_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D)),
        ("THEMEDARK-182 its label", |colors| colors.document_tab_uncolored_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    for (case, color_token, expected) in cases {
        assert_eq!(color_token(&theme.colors), expected, "case: {case}");
    }
}

/// Covers GITBAR-002 for the space around and in a status bar item.
#[test]
fn dark_theme_when_called_should_space_status_bar_items_as_measured() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    assert_eq!(metrics.status_bar_item_icon_gap, LogicalPixels::new(8.0));
    let gap_between_items = 2.0 * metrics.status_bar_item_padding.get();
    assert!((24.0..=30.0).contains(&gap_between_items), "GITBAR-002: the gap between two items: {gap_between_items}");
}

/// Covers BUILD-054, GITBAR-002, GITBAR-007, THEMEDARK-219 and THEMEDARK-247 for the parts of a status bar item.
#[test]
fn dark_theme_when_called_should_give_the_parts_of_status_bar_items_their_colors_and_sizes() {
    // Act
    let theme = dark_theme();

    // Assert
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    assert_eq!(colors.status_bar_progress_filled, ThemeColor::rgb(0x06, 0xB0, 0x25));
    assert_eq!(colors.status_bar_progress_rest, ThemeColor::rgb(0xE6, 0xE6, 0xE6));
    assert_eq!(colors.status_bar_progress_border, ThemeColor::rgb(0xBC, 0xBC, 0xBC));
    assert_eq!(colors.status_bar_warning_dot, ThemeColor::rgb(0xFF, 0xE3, 0x9E));
    assert!(colors.status_bar_item_hover_fill.brightness() > colors.status_bar_fill.brightness(), "lighter than the bar");
    assert!(colors.status_bar_item_hover_fill.brightness() < colors.status_bar_text.brightness(), "the text stays readable on it");
    assert_eq!(metrics.status_bar_progress_width, LogicalPixels::new(100.0));
    assert_eq!(metrics.status_bar_progress_height, LogicalPixels::new(15.0));
    assert_eq!((metrics.status_bar_triangle_width, metrics.status_bar_triangle_height), (LogicalPixels::new(8.0), LogicalPixels::new(4.0)));
    assert_eq!(metrics.status_bar_triangle_gap, LogicalPixels::new(7.0));
    assert!(metrics.status_bar_warning_dot_size.get() * 2.0 <= metrics.icon_size.get(), "the dot leaves the glyph visible");
}

/// Returns how far `first` and `second` stand apart, from 1 to 21, with the formula for web pages (WCAG 2) that THEMEDARK-220 uses.
fn contrast(first: ThemeColor, second: ThemeColor) -> f64 {
    let luminance = |color: ThemeColor| -> f64 {
        let [red, green, blue, _] = color.to_rgba().to_be_bytes().map(|channel| {
            let share = f64::from(channel) / 255.0;
            if share <= 0.040_45 { share / 12.92 } else { ((share + 0.055) / 1.055).powf(2.4) }
        });
        0.2126_f64.mul_add(red, 0.7152_f64.mul_add(green, 0.0722 * blue))
    };
    let (first, second) = (luminance(first) + 0.05, luminance(second) + 0.05);
    first.max(second) / first.min(second)
}

/// Covers OUTCOLOR-070, THEMEDARK-210, THEMEDARK-212 and THEMEDARK-220 to THEMEDARK-222.
#[test]
fn dark_theme_when_called_should_give_the_text_of_the_output_readable_colors() {
    // Arrange
    let texts: [(&str, ColorToken, ThemeColor); 13] = [
        ("THEMEDARK-210 text", |colors| colors.output_text, ThemeColor::rgb(0xF1, 0xF1, 0xF1)),
        ("THEMEDARK-220 Build Message", |colors| colors.output_build_message, ThemeColor::rgb(0x7E, 0xE0, 0x7E)),
        ("THEMEDARK-220 Build Text", |colors| colors.output_build_text, ThemeColor::rgb(0x99, 0x99, 0x99)),
        ("THEMEDARK-220 Error", |colors| colors.output_error, ThemeColor::rgb(0xF9, 0x73, 0x7B)),
        ("THEMEDARK-220 Warning", |colors| colors.output_warning, ThemeColor::rgb(0xFF, 0xDE, 0x91)),
        ("THEMEDARK-220 Information", |colors| colors.output_information, ThemeColor::rgb(0x51, 0xB4, 0xFF)),
        ("THEMEDARK-220 Custom 1", |colors| colors.output_first_custom, ThemeColor::rgb(0xFF, 0x8C, 0x00)),
        ("THEMEDARK-220 Custom 2", |colors| colors.output_second_custom, ThemeColor::rgb(0xE9, 0x96, 0x7A)),
        ("THEMEDARK-220 Custom 3", |colors| colors.output_third_custom, ThemeColor::rgb(0xC7, 0x7D, 0xDB)),
        ("THEMEDARK-220 Custom 4", |colors| colors.output_fourth_custom, ThemeColor::rgb(0xB5, 0x83, 0x5A)),
        ("THEMEDARK-221 time stamp", |colors| colors.output_time_stamp, ThemeColor::rgb(0x64, 0x95, 0xED)),
        ("THEMEDARK-222 file name of a find result", |colors| colors.find_result_file_name, ThemeColor::rgb(0x99, 0x99, 0x99)),
        ("THEMEDARK-222 found text", |colors| colors.find_result_found_text, ThemeColor::rgb(0x7E, 0xE0, 0x7E)),
    ];

    // Act
    let theme = dark_theme();

    // Assert
    let colors = &theme.colors;
    assert_eq!(colors.output_fill, ThemeColor::rgb(0x25, 0x25, 0x26), "THEMEDARK-210");
    assert_eq!(colors.output_opened_line_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-212");
    assert_eq!(colors.output_opened_line_border, ThemeColor::rgb(0x70, 0x70, 0x70), "THEMEDARK-212");
    for (case, token, expected) in texts {
        let color = token(colors);
        assert_eq!(color, expected, "case: {case}");
        let actual = contrast(color, colors.output_fill);
        assert!(actual >= 4.5, "case: {case}: the contrast to the text area is {actual:.2}");
    }
}

/// Covers OUTPUT-002 and OUTPUT-004 for the sizes in the Output window.
#[test]
fn dark_theme_when_called_should_size_the_output_window_as_specified() {
    // Act
    let theme = dark_theme();

    // Assert
    let metrics = &theme.metrics;
    assert_eq!(metrics.output_text_inset, LogicalPixels::new(13.0));
    assert_eq!((metrics.output_source_box_width, metrics.output_source_box_minimum_width), (LogicalPixels::new(230.0), LogicalPixels::new(80.0)));
}

/// Covers THEMEDARK-780: the sizes in the Immediate window, and that the remark behind an agent's input is dimmer than the text and can be read.
#[test]
fn dark_theme_when_called_should_size_and_color_the_immediate_window_as_specified() {
    // Act
    let theme = dark_theme();

    // Assert
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    assert_eq!((metrics.immediate_line_height, metrics.immediate_text_inset), (LogicalPixels::new(15.0), LogicalPixels::new(3.0)));
    let [text, remark] = [colors.output_text, colors.text_dim].map(|color| contrast(color, colors.output_fill));
    assert!(text > remark && remark >= 4.5, "{text:.2} {remark:.2}");
}

/// Covers the measurements of specs/search/find-in-files.md and THEMEDARK-302 for the windows of Find in Files.
#[test]
fn dark_theme_when_called_should_size_and_color_the_windows_of_find_in_files_as_specified() {
    // Act
    let theme = dark_theme();

    // Assert
    let (metrics, pixels) = (&theme.metrics, LogicalPixels::new);
    assert_eq!(theme.colors.wrong_field, ThemeColor::rgb(0xF1, 0xBB, 0xBD), "THEMEDARK-302");
    assert_eq!((metrics.find_text_box_height, metrics.find_check_box_pitch), (pixels(25.0), pixels(24.0)));
    assert_eq!((metrics.find_button_width, metrics.find_button_height, metrics.find_button_gap), (pixels(106.0), pixels(23.0), pixels(8.0)));
    assert_eq!((metrics.find_button_pitch, metrics.find_results_row_height), (pixels(39.0), pixels(19.0)));
    assert!(metrics.find_button_pitch > metrics.find_button_height && metrics.find_check_box_pitch > metrics.find_check_box_size, "rows do not overlap");
}

/// Covers QUICKFIND-050 and the measurements of specs/search/quick-find.md: the parts of the box fill it as measured.
#[test]
fn dark_theme_when_called_should_size_the_box_of_quick_find_as_measured() {
    // Arrange
    let metrics = dark_theme().metrics;

    // Act
    let button = metrics.toolbar_button_width.get();
    let buttons_width = [metrics.find_box_button_gap.get(), button, metrics.find_box_menu_button_width.get(), button].iter().sum::<f32>();
    let rows = [metrics.find_box_text_height.get(), metrics.find_box_option_size.get(), metrics.find_box_line_height.get()].iter().sum::<f32>();

    // Assert
    let inner_width = metrics.find_box_width.get() - 2.0;
    assert!((inner_width - metrics.find_box_text_left.get() - buttons_width - 1.0 - 195.0).abs() < f32::EPSILON, "the search text is 195 px wide");
    assert!((rows + 3.0 * metrics.find_box_gap.get() - 58.0).abs() < f32::EPSILON, "the box is 58 px high inside");
    assert!(metrics.find_box_grip_area > metrics.find_box_grip_size && metrics.find_box_grip_area < metrics.find_box_text_left, "the grip is beside the text");
}

/// Covers THEMEDARK-160 to THEMEDARK-171 and THEMEDARK-184: the colors of the Git Changes window and the boxes it shares with the other Git windows.
#[test]
fn dark_theme_when_called_should_color_the_git_windows_with_their_measured_values() {
    // Arrange
    let theme = dark_theme();
    let colors = &theme.colors;
    let rgb = ThemeColor::rgb;

    // Assert
    assert_eq!(colors.git_box_border, rgb(0x6A, 0x6A, 0x75), "THEMEDARK-160");
    assert_eq!(colors.git_box_fill, rgb(0x33, 0x33, 0x33), "THEMEDARK-160");
    assert_eq!(colors.git_message_box_line, rgb(0x6A, 0x6A, 0x75), "THEMEDARK-160");
    assert_eq!(colors.git_box_placeholder, rgb(0x99, 0x99, 0x99), "THEMEDARK-161");
    assert_eq!(colors.git_box_text, rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-161");
    assert_eq!(colors.git_button_fill, rgb(0x3F, 0x3F, 0x46), "THEMEDARK-162");
    assert_eq!(colors.git_button_border, rgb(0x54, 0x54, 0x5C), "THEMEDARK-162");
    assert_eq!(colors.git_button_text, rgb(0xF1, 0xF1, 0xF1), "THEMEDARK-162");
    assert_eq!(colors.git_button_disabled_fill, rgb(0x25, 0x25, 0x26), "THEMEDARK-162");
    assert_eq!(colors.git_button_disabled_border, rgb(0x3F, 0x3F, 0x42), "THEMEDARK-162");
    assert_eq!(colors.git_branch_box_fill, rgb(0x38, 0x38, 0x38), "THEMEDARK-163");
    assert_eq!(colors.git_branch_box_border, rgb(0x42, 0x42, 0x42), "THEMEDARK-163");
    assert_eq!(colors.git_branch_box_text, rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-163");
    assert_eq!(colors.git_branch_box_open_fill, rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-163");
    assert_eq!(colors.git_operation_glyph, rgb(0xE2, 0xE2, 0xE2), "THEMEDARK-164");
    assert_eq!(colors.git_operation_glyph_highlighted, rgb(0xE6, 0xE6, 0xE6), "THEMEDARK-164");
    assert_eq!(colors.git_operation_glyph_disabled, rgb(0x4F, 0x4F, 0x4F), "THEMEDARK-164");
    assert_eq!(colors.git_section_name, rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-165");
    assert_eq!(colors.git_commits_text, rgb(0xD6, 0xD6, 0xD6), "THEMEDARK-165");
    assert_eq!(colors.git_commits_link, rgb(0xD6, 0xD6, 0xD6), "THEMEDARK-165");
    assert_eq!(colors.git_empty_section_text, rgb(0xD6, 0xD6, 0xD6), "THEMEDARK-165");
    assert_eq!(colors.git_tree_file_text, rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-166");
    assert_eq!(colors.git_tree_dim_text, rgb(0xD6, 0xD6, 0xD6), "THEMEDARK-166");
    assert_eq!(colors.git_tree_row_hover_fill, rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-167");
    assert_eq!(colors.git_header_button_hover_fill, rgb(0x54, 0x54, 0x5C), "THEMEDARK-168");
    assert_eq!(colors.git_header_button_hover_border, rgb(0x6A, 0x6A, 0x75), "THEMEDARK-168");
    assert_eq!(colors.git_header_button_hover_glyph, rgb(0xE9, 0xE9, 0xE9), "THEMEDARK-168");
    assert_eq!(colors.git_amend_box_outline, rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-169");
    assert_eq!(colors.git_amend_label, rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-169");
    assert_eq!(colors.git_section_hover_line, rgb(0x83, 0xBE, 0xEB), "THEMEDARK-170");
    assert_eq!(colors.git_message_bar_fill, rgb(0x43, 0x35, 0x19), "THEMEDARK-184");
    assert_eq!(colors.git_message_bar_text, rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-184");
    assert!(colors.git_box_fill.brightness() > colors.tool_window_background.brightness(), "the message box stands on the window");
    assert!(colors.git_button_text.brightness() > colors.git_button_fill.brightness(), "the label is readable on the button");
}

/// Covers the measurements of specs/git/git-changes.md: the sizes of the Git Changes window.
#[test]
fn dark_theme_when_called_should_size_the_git_changes_window_as_measured() {
    // Arrange
    let metrics = dark_theme().metrics;
    let pixels = LogicalPixels::new;

    // Assert
    assert_eq!(metrics.git_changes_minimum_width, pixels(250.0), "GITCHANGES-005");
    assert_eq!((metrics.git_changes_side_inset, metrics.git_changes_branch_box_text_inset), (pixels(7.0), pixels(7.0)), "GITCHANGES-020");
    assert_eq!((metrics.git_changes_branch_box_height, metrics.git_changes_branch_box_arrow_width), (pixels(23.0), pixels(15.0)), "GITCHANGES-020");
    assert_eq!(metrics.git_changes_message_text_height, pixels(49.0), "GITCHANGES-030");
    assert_eq!(metrics.git_changes_message_strip_height, pixels(24.0), "GITCHANGES-030");
    let message_box_height =
        metrics.git_changes_message_text_height.get() + metrics.git_changes_message_strip_height.get() + 3.0 * metrics.git_changes_border.get();
    assert!((message_box_height - 76.0).abs() < f32::EPSILON, "GITCHANGES-030: the message box is 76 px high with its borders and the line inside");
    assert_eq!((metrics.git_changes_commit_button_height, metrics.git_changes_commit_button_arrow_width), (pixels(23.0), pixels(15.0)), "GITCHANGES-034");
    assert_eq!((metrics.git_changes_amend_box, metrics.git_changes_amend_label_gap), (pixels(13.0), pixels(4.0)), "GITCHANGES-070");
    assert_eq!(metrics.git_changes_section_header_height, pixels(21.0), "GITCHANGES-006");
    assert_eq!(metrics.git_changes_section_header_button, pixels(18.0), "GITCHANGES-007");
    assert_eq!(metrics.git_changes_section_header_chevron, pixels(16.0), "GITCHANGES-006");
    assert_eq!(metrics.git_changes_min_tree_rows, 3, "GITCHANGES-004");
    assert_eq!(metrics.git_changes_message_issue_size, pixels(14.0), "GITCHANGES-030");
    assert_eq!(metrics.git_changes_section_spacing, pixels(18.0), "GITCHANGES-003");
    assert_eq!(metrics.git_changes_tree_row_height, pixels(20.0), "GITCHANGES-045");
    assert_eq!(metrics.git_changes_tree_indent, pixels(16.0), "GITCHANGES-045");
    assert_eq!(metrics.git_changes_branch_box_text_right_inset, pixels(7.0), "GITCHANGES-020");
    assert_eq!(metrics.git_changes_bottom_inset, pixels(4.0), "GITCHANGES-004");
    assert_eq!(metrics.git_changes_filter_height, pixels(21.0), "GITCHANGES-082");
    assert_eq!(metrics.git_changes_filter_gap, pixels(4.0), "GITCHANGES-082");
    assert_eq!(metrics.git_changes_filter_glyph_size, pixels(14.0), "GITCHANGES-082");
    assert_eq!(metrics.git_changes_list_path_offset, pixels(150.0), "GITCHANGES-081");
}

/// Covers GITCHANGES-048 and GITCHANGES-052: the sizes of the parts at the right of a tree row.
#[test]
fn dark_theme_when_called_should_size_the_parts_at_the_right_of_a_tree_row() {
    // Act
    let metrics = dark_theme().metrics;

    // Assert
    assert_eq!(metrics.tree_row_button_width, LogicalPixels::new(18.0), "GITCHANGES-052");
    assert_eq!(metrics.tree_row_letter_slot, LogicalPixels::new(20.0), "GITCHANGES-048");
    assert_eq!(metrics.tree_row_strikethrough, LogicalPixels::new(1.0), "GITCHANGES-048");
    assert!(metrics.tree_row_letter_slot > metrics.tree_row_button_width, "the letter has room beside the buttons");
}

/// Covers GITLINK-020 and GITLINK-022: the status glyph of a tree row fits in its slot, which is narrower than an icon so that a row without one keeps its
/// place.
#[test]
fn dark_theme_when_called_should_size_the_status_glyph_inside_its_slot() {
    // Act
    let metrics = dark_theme().metrics;

    // Assert
    assert!(metrics.tree_status_slot_width.get() > 0.0, "the slot always keeps its place");
    assert!(metrics.tree_status_glyph_size.get() > 0.0, "the glyph shows");
    assert!(metrics.tree_status_glyph_size < metrics.tree_status_slot_width, "the glyph fits in its slot");
    assert!(metrics.tree_status_slot_width < metrics.icon_size, "the slot is narrower than a node icon");
    assert!(metrics.tree_status_glyph_size < metrics.tree_row_height, "the glyph fits in the row");
}

/// Covers THEMEDARK-059 and THEMEDARK-291: the colors of the change marks, each role its own token.
#[test]
fn dark_theme_when_called_should_color_the_change_marks_as_specified() {
    // Arrange
    let rgb = ThemeColor::rgb;

    // Act
    let colors = dark_theme().colors;

    // Assert
    assert_eq!((colors.change_mark, colors.change_mark_saved), (rgb(0xD0, 0xB1, 0x32), rgb(0x10, 0x7C, 0x10)), "THEMEDARK-059");
    assert_eq!((colors.change_mark_added, colors.change_mark_changed), (rgb(0x10, 0x7C, 0x10), rgb(0x00, 0x78, 0xD4)), "THEMEDARK-291");
    assert_eq!((colors.change_mark_changed_stripes, colors.change_mark_deleted), (rgb(0x1C, 0x26, 0x2D), rgb(0xDF, 0x62, 0x62)), "THEMEDARK-291");
}

/// Covers EDITOR-007, EDITOR-008, EDITOR-133 and EDITOR-038: the sizes of the change marks in the margin and in the scroll bar.
#[test]
fn dark_theme_when_called_should_size_the_change_marks_for_every_kind() {
    // Act
    let metrics = dark_theme().metrics;

    // Assert
    assert!(metrics.editor_change_mark_border.get() > 0.0 && metrics.editor_change_mark_border < metrics.editor_change_mark_width, "EDITOR-008");
    assert!(metrics.editor_change_mark_stripe_period > metrics.editor_change_mark_stripe_thickness, "EDITOR-133");
    assert!(metrics.editor_change_mark_triangle_width.get() > 0.0 && metrics.editor_change_mark_triangle_height.get() > 0.0, "EDITOR-133");
    assert!(metrics.editor_change_mark_scroll_width.get() > 0.0 && metrics.editor_change_mark_scroll_width <= metrics.editor_scroll_bar_width, "EDITOR-038");
    assert!(metrics.editor_change_mark_scroll_min_height.get() > 0.0, "EDITOR-038");
}

/// Covers GITBAR-013 and GITBRANCH-001: the repository picker above the status bar has the size of the branch picker there.
#[test]
fn dark_theme_when_called_should_size_the_repository_picker_like_the_branch_picker_above_the_status_bar() {
    // Act
    let metrics = dark_theme().metrics;

    // Assert
    assert_eq!(metrics.git_repository_picker_width, LogicalPixels::new(350.0));
    assert_eq!(metrics.git_repository_picker_maximum_height, LogicalPixels::new(320.0));
    assert!(metrics.git_repository_picker_spacing > LogicalPixels::new(0.0));
    assert!(metrics.git_repository_picker_spacing < metrics.menu_row_height);
}

/// Covers THEMEDARK-172, THEMEDARK-173 and THEMEDARK-048: the colors of the branch picker, its glyphs and their badges.
#[test]
fn dark_theme_when_called_should_color_the_branch_picker_with_its_measured_values() {
    // Arrange
    let colors = dark_theme().colors;
    let rgb = ThemeColor::rgb;

    // Assert
    assert_eq!(colors.git_branch_picker_fill, rgb(0x2E, 0x2E, 0x2E), "THEMEDARK-172");
    assert_eq!(colors.git_branch_picker_border, rgb(0x42, 0x42, 0x42), "THEMEDARK-172");
    assert_eq!(colors.git_branch_picker_list_line, rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-172");
    assert_eq!(colors.git_branch_picker_tab_text, rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-172");
    assert_eq!(colors.git_branch_picker_branch_text, rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-172");
    assert_eq!(colors.git_branch_picker_tab_hover_text, rgb(0x99, 0x99, 0x99), "THEMEDARK-172");
    assert_eq!(colors.git_branch_picker_tab_line, rgb(0x99, 0x99, 0x99), "THEMEDARK-172");
    assert_eq!(colors.git_branch_picker_row_fill, rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-172");
    assert_eq!(colors.git_branch_picker_row_border, rgb(0x70, 0x70, 0x70), "THEMEDARK-172");
    assert_eq!(colors.git_branch_picker_tab_hover_text, colors.git_branch_picker_tab_line, "the hovered tab and the line share a color");
    assert_eq!(colors.git_branch_glyph, rgb(0xE2, 0xE2, 0xE2), "THEMEDARK-173");
    assert_eq!(colors.git_branch_glyph_dark, rgb(0xB8, 0xB8, 0xB8), "THEMEDARK-173");
    assert_eq!(colors.git_branch_badge_remote, rgb(0x51, 0xB4, 0xFF), "THEMEDARK-173");
    assert_eq!(colors.git_branch_badge_remote_menu, rgb(0x5D, 0xB9, 0xFF), "THEMEDARK-173");
    assert_eq!(colors.git_branch_badge_following, rgb(0x7E, 0xE0, 0x7E), "THEMEDARK-173");
    assert_eq!(colors.git_branch_picker_row_border, colors.highlight_border, "THEMEDARK-048");
    assert_eq!(colors.git_branch_picker_fill, colors.dialog_title_bar_fill, "the picker has the tool window's dark fill");
}

/// Covers the measurements of specs/git/branches.md: the branch picker, its rows and the branch dialogs.
#[test]
fn dark_theme_when_called_should_size_the_branch_picker_and_its_dialogs_as_measured() {
    // Arrange
    let metrics = dark_theme().metrics;
    let pixels = LogicalPixels::new;

    // Assert
    assert_eq!((metrics.git_branch_picker_width, metrics.git_branch_picker_height), (pixels(400.0), pixels(425.0)), "GITBRANCH-001");
    assert_eq!((metrics.git_branch_picker_status_width, metrics.git_branch_picker_status_height), (pixels(350.0), pixels(320.0)), "GITBAR-011");
    assert_eq!(metrics.git_branch_picker_filter_height, pixels(22.0), "GITBRANCH-002");
    assert_eq!(metrics.git_branch_picker_filter_text_inset, pixels(9.0), "GITBRANCH-002");
    assert_eq!(metrics.git_branch_picker_new_branch_width, pixels(78.0), "GITBRANCH-002");
    assert_eq!(metrics.git_branch_picker_new_branch_height, pixels(23.0), "GITBRANCH-002");
    assert_eq!(metrics.git_branch_picker_tabs_left, pixels(15.0), "GITBRANCH-002");
    assert_eq!(metrics.git_branch_picker_second_tab_left, pixels(64.0), "GITBRANCH-002");
    assert_eq!(metrics.git_branch_picker_tab_line_height, pixels(2.0), "GITBRANCH-002");
    assert_eq!(metrics.git_branch_picker_row_height, pixels(26.0), "GITBRANCH-004");
    assert_eq!(metrics.git_branch_picker_row_glyph_left, pixels(11.0), "GITBRANCH-004");
    assert_eq!(metrics.git_branch_picker_row_highlight_left, pixels(2.0), "GITBRANCH-007");
    assert_eq!(metrics.git_branch_picker_row_highlight_right, pixels(18.0), "GITBRANCH-007");
    let name_left = metrics.git_branch_picker_row_glyph_left.get() + metrics.icon_size.get() + metrics.git_branch_picker_row_glyph_gap.get();
    assert!((name_left - 31.0).abs() < f32::EPSILON, "GITBRANCH-004: the name begins 31 px from the picker's left border");
    let filter_width = metrics.git_branch_picker_width.get()
        - 2.0 * metrics.git_changes_border.get()
        - metrics.git_branch_picker_side_inset.get()
        - metrics.git_branch_picker_right_inset.get()
        - metrics.git_branch_picker_filter_button_gap.get()
        - metrics.git_branch_picker_new_branch_width.get()
        - metrics.git_branch_picker_button_gap.get()
        - metrics.git_branch_picker_more_width.get();
    assert!((filter_width - 272.0).abs() < f32::EPSILON, "GITBRANCH-002: the filter box is 272 px wide at the picker's width");
    assert_eq!((metrics.git_branch_create_dialog_width, metrics.git_branch_create_dialog_height), (pixels(500.0), pixels(239.0)), "GITBRANCH-040");
    assert_eq!((metrics.git_branch_rename_dialog_width, metrics.git_branch_rename_dialog_height), (pixels(484.0), pixels(111.0)), "GITBRANCH-050");
    assert!(metrics.git_branch_dialog_base_list_min_height < metrics.git_branch_dialog_base_list_max_height);
}

/// Covers THEMEDARK-260, COVERAGE-020 and COVERAGE-021: the marks of the six kinds of lines have the colors and the sizes of the specs, and the column in
/// the scroll bar fits beside the change marks and the marks of features.
#[test]
fn dark_theme_when_called_should_size_and_color_the_marks_of_code_coverage() {
    // Arrange
    let theme = dark_theme();
    let (metrics, colors) = (theme.metrics, theme.colors);
    let rgb = ThemeColor::rgb;

    // Assert
    assert_eq!(
        [colors.coverage_covered, colors.coverage_partially_covered, colors.coverage_uncovered],
        [rgb(0x10, 0x87, 0x18), rgb(0xFF, 0xA5, 0x00), rgb(0xF4, 0x4B, 0x56)]
    );
    assert_eq!(
        [colors.coverage_changed, colors.coverage_new, colors.coverage_not_included],
        [rgb(0xB5, 0x83, 0x5A), rgb(0xC7, 0x7D, 0xDB), rgb(0x99, 0x99, 0x99)]
    );
    assert_eq!(metrics.editor_line_bar_width.get(), 4.0);
    assert_eq!((metrics.editor_line_bar_scroll_mark_width.get(), metrics.editor_line_bar_scroll_mark_height.get()), (5.0, 3.0));
    let column_end = metrics.editor_change_mark_scroll_width.get() + metrics.editor_line_bar_scroll_mark_width.get();
    assert!(column_end <= metrics.editor_scroll_mark_left.get());
}

/// Covers THEMEDARK-334 and the measurements of specs/editor/inheritance-margin.md: the inheritance margin's size, its list's rows and insets, and its
/// colors.
#[test]
fn dark_theme_when_called_should_size_and_color_the_inheritance_margin_and_its_list() {
    // Arrange
    let theme = dark_theme();
    let metrics = theme.metrics;
    let colors = theme.colors;
    let pixels = LogicalPixels::new;

    // Assert
    assert_eq!((metrics.editor_inheritance_margin, metrics.editor_inheritance_border), (pixels(18.0), pixels(1.0)), "INHERIT-001, INHERIT-007");
    assert_eq!(metrics.inheritance_menu_max_height, pixels(400.0), "INHERIT-010");
    assert_eq!(metrics.inheritance_menu_padding, pixels(2.0), "INHERIT-011");
    assert_eq!(
        (
            metrics.inheritance_menu_heading_icon_left,
            metrics.inheritance_menu_heading_text_left,
            metrics.inheritance_menu_target_icon_left,
            metrics.inheritance_menu_target_text_left
        ),
        (pixels(7.0), pixels(31.0), pixels(22.0), pixels(46.0)),
        "INHERIT-011"
    );
    assert_eq!(
        (
            metrics.inheritance_menu_scroll_column,
            metrics.inheritance_menu_scroll_width,
            metrics.inheritance_menu_scroll_inset,
            metrics.inheritance_menu_scroll_arrow_width,
            metrics.inheritance_menu_scroll_arrow_height
        ),
        (pixels(18.0), pixels(9.0), pixels(5.0), pixels(7.0), pixels(4.0)),
        "INHERIT-010"
    );
    assert_eq!(colors.inheritance_menu_heading_fill, ThemeColor::rgb(0x33, 0x33, 0x33), "THEMEDARK-334");
    assert_eq!(colors.inheritance_menu_scroll_arrow, ThemeColor::rgb(0x99, 0x99, 0x99), "THEMEDARK-334");
    assert_eq!(colors.scroll_bar_thumb, ThemeColor::rgb(0x4D, 0x4D, 0x4D), "the list's thumb is the scroll bar thumb");
    assert_eq!(colors.menu_fill, ThemeColor::rgb(0x2E, 0x2E, 0x2E), "the hover box and list use the menu fill");
    assert_eq!(colors.menu_border, ThemeColor::rgb(0x42, 0x42, 0x42), "the hover box and list use the menu border");
}

/// Covers THEMEDARK-812, THEMEDARK-813 and SCROLLBAR-010: the arrows and the thumb of a scroll bar have the observed colors under the pointer, in which they
/// can be told from what they are otherwise, and an arrow goes as far to the side as observed.
#[test]
fn dark_theme_when_called_should_have_the_look_of_a_scroll_bar_under_the_pointer() {
    // Act
    let theme = dark_theme();

    // Assert
    let colors = theme.colors;
    assert_eq!(colors.scroll_bar_arrow_lit_fill, ThemeColor::rgb(0x99, 0x99, 0x99));
    assert_eq!(colors.scroll_bar_arrow_lit, ThemeColor::rgb(0x1F, 0x1F, 0x1F));
    assert_eq!(colors.scroll_bar_thumb_lit, ThemeColor::rgb(0x99, 0x99, 0x99));
    assert_ne!(colors.scroll_bar_arrow_lit, colors.scroll_bar_arrow);
    assert_ne!(colors.scroll_bar_thumb_lit, colors.scroll_bar_thumb);
    assert_eq!(theme.metrics.scroll_arrow_side_step, LogicalPixels::new(12.0));
}

/// Covers THEMEDARK-126: the square between the scroll bars of a tree has the measured color, which is neither that of the tracks nor of the thumbs.
#[test]
fn dark_theme_when_called_should_have_the_color_of_the_square_between_scroll_bars() {
    // Act
    let colors = dark_theme().colors;

    // Assert
    assert_eq!(colors.scroll_bar_corner, ThemeColor::rgb(0x66, 0x66, 0x66));
    assert!(![colors.scroll_bar_track, colors.scroll_bar_thumb].contains(&colors.scroll_bar_corner));
}

/// Covers THEMEDARK-420, THEMEDARK-421 and the measurements of specs/test/test-explorer.md: the text of a faded row and of a slow test's duration, and the
/// places of the arrow, the glyph and the name in a row of a tree.
#[test]
fn dark_theme_when_called_should_color_and_place_what_stands_in_the_rows_of_a_tree_list() {
    // Arrange
    let theme = dark_theme();
    let metrics = theme.metrics;
    let colors = theme.colors;

    // Assert
    assert_eq!(colors.list_faded_text, ThemeColor::rgb(0x7B, 0x7B, 0x7B), "THEMEDARK-420");
    assert_eq!(colors.list_warning_text, colors.output_warning, "THEMEDARK-421");
    assert!(colors.list_faded_text.brightness() < colors.text_dim.brightness());
    let icon_left = metrics.list_cell_inset.get() + metrics.list_fold_slot_width.get();
    assert!((icon_left - 18.0).abs() < f32::EPSILON, "TESTEXP-020: the glyph of 14 px, in an icon of 16 px, begins 19 px from the list's left edge");
    let name_left = icon_left + metrics.icon_size.get() + metrics.list_leading_icon_gap.get();
    assert!((name_left - 39.0).abs() < f32::EPSILON, "TESTEXP-020: the name begins 39 px from the list's left edge");
}

/// Covers the measurements of specs/test/test-explorer.md (TESTEXP-001, TESTEXP-002, TESTEXP-004 and TESTEXP-021): the widths of the Test Explorer's columns
/// and of its search box, its status line and the border before its details.
#[test]
fn dark_theme_when_called_should_size_the_parts_of_the_test_explorer() {
    // Arrange
    let metrics = dark_theme().metrics;

    // Assert
    let widths = [metrics.test_explorer_duration_width, metrics.test_explorer_traits_width, metrics.test_explorer_message_width].map(LogicalPixels::get);
    assert_eq!(widths.map(f32::to_bits), [75.0_f32, 50.0, 117.0].map(f32::to_bits), "TESTEXP-021");
    assert!((metrics.test_explorer_search_box_width.get() - 246.0).abs() < f32::EPSILON, "TESTEXP-002");
    assert!(metrics.test_explorer_search_box_width.get() > metrics.toolbar_search_box_minimum_width.get());
    assert!((metrics.test_explorer_status_height.get() - 24.0).abs() < f32::EPSILON, "TESTEXP-004");
    assert!(metrics.test_explorer_status_height.get() >= metrics.list_row_height.get(), "the status line holds a line of text");
    assert!((metrics.test_explorer_details_border.get() - 3.0).abs() < f32::EPSILON, "TESTEXP-001");
    assert!((metrics.test_explorer_list_fraction - 0.52).abs() < f32::EPSILON, "TESTEXP-001");
    assert!((metrics.test_explorer_narrow_width.get() - 700.0).abs() < f32::EPSILON, "TESTEXP-001");
    assert!(metrics.test_explorer_details_inset.get() > metrics.list_cell_inset.get(), "TESTEXP-050: the details stand further in than a list's text");
}

/// Covers BRACKET-013 and THEMEDARK-562: the mark of a bracket stands out from the text area and from the marks that it can lie over, and brackets can be read
/// on it.
#[test]
fn dark_theme_when_called_should_mark_brackets_readably() {
    // Arrange
    let colors = dark_theme().colors;
    let behind = [colors.editor_surface, colors.selection_fill, colors.symbol_definition, colors.symbol_reference, colors.selected_text_match];

    // Assert
    assert_eq!(colors.matching_bracket, ThemeColor::rgb(0x4B, 0x4B, 0x4B), "THEMEDARK-562");
    assert_eq!(colors.matching_bracket_border, ThemeColor::rgb(0x8C, 0x8C, 0x8C), "THEMEDARK-562");
    assert!(contrast(colors.editor_text, colors.matching_bracket) >= 4.5, "a bracket on its mark");
    assert!(contrast(colors.matching_bracket, colors.editor_surface) >= 1.8, "the mark on the text area");
    for other in behind {
        assert!(contrast(colors.matching_bracket_border, other) >= 1.6, "the border on {other:?}");
    }
}

/// Covers BRACKET-020 and THEMEDARK-563: the colors of the levels are told apart from each other, from every color of code and from the not-implemented red,
/// and can be read on the text area and on the mark of a bracket.
#[test]
fn dark_theme_when_called_should_give_the_levels_of_brackets_colors_of_their_own() {
    // Arrange
    let theme = dark_theme();
    let colors = &theme.colors;
    let distance = |first: ThemeColor, second: ThemeColor| -> f64 {
        let channels = first.to_rgba().to_be_bytes().into_iter().zip(second.to_rgba().to_be_bytes());
        channels.map(|(one, other)| (f64::from(one) - f64::from(other)).powi(2)).sum::<f64>().sqrt()
    };
    let of_code = Classification::WELL_KNOWN.into_iter().filter_map(|kind| Some((kind.name(), theme.classification_styles.style_for(kind.name())?.color)));
    let of_code: Vec<(&str, ThemeColor)> = of_code.chain([("not implemented", colors.not_implemented_text)]).collect();

    // Assert
    let rgb = ThemeColor::rgb;
    assert_eq!(colors.bracket_levels, [rgb(0xFF, 0xC8, 0x3D), rgb(0xE0, 0x60, 0xFF), rgb(0x7C, 0xE0, 0x3A), rgb(0x00, 0xD7, 0xFF)], "THEMEDARK-563");
    for (level, color) in colors.bracket_levels.into_iter().enumerate() {
        assert!(contrast(color, colors.editor_surface) >= 4.5, "level {level} on the text area");
        assert!(contrast(color, colors.matching_bracket) >= 3.0, "level {level} on the mark");
        for other in colors.bracket_levels.into_iter().skip(level + 1) {
            assert!(distance(color, other) >= 120.0, "level {level} and {other:?}");
        }
        for (kind, other) in &of_code {
            assert!(distance(color, *other) >= 60.0, "level {level} and {kind}");
        }
    }
}

/// Covers THEMEDARK-595 and INVISCHAR-001: the marks of white space can be seen on the editor's background, but stay behind all text, and the arrow of a tab
/// is larger than the dot of a space.
#[test]
fn dark_theme_when_called_should_draw_white_space_darker_than_text() {
    // Arrange
    let theme = dark_theme();
    let colors = &theme.colors;

    // Assert
    assert_eq!(colors.white_space_mark.to_rgba(), 0x5A5A_5AFF, "THEMEDARK-595");
    assert!(colors.white_space_mark.brightness() > colors.editor_surface.brightness().saturating_add(40));
    assert!(colors.white_space_mark.brightness() < colors.line_number.brightness());
    assert!(theme.metrics.editor_tab_arrow_head > theme.metrics.editor_space_dot);
}

/// Covers THEMEDARK-596 and INVISCHAR-011: the code of a character that cannot be seen stands out from the code around it.
#[test]
fn dark_theme_when_called_should_draw_placeholders_in_a_color_of_their_own() {
    // Act
    let colors = dark_theme().colors;

    // Assert
    assert_eq!(colors.character_placeholder.to_rgba(), 0xD7A6_5AFF, "THEMEDARK-596");
    assert_ne!(colors.character_placeholder, colors.editor_text);
    assert_ne!(colors.character_placeholder, colors.white_space_mark);
}

/// Covers SYNTAX-085, SYNTAX-090 and THEMEDARK-550: the text of unnecessary code is 67% opaque, which over the editor's background comes near to the measured
/// colors, as the specification says how near.
#[test]
fn dark_theme_when_called_should_fade_unnecessary_code_nearly_to_the_measured_colors() {
    // Arrange
    let colors = dark_theme().colors;
    let measured = [
        ("keyword", [0x56, 0x9C, 0xD6], [0x3A, 0x6A, 0x9B]),
        ("plain text", [0xDC, 0xDC, 0xDC], [0xA1, 0xA1, 0xA1]),
        ("class name", [0x4E, 0xC9, 0xB0], [0x35, 0x90, 0x7A]),
        ("method name", [0xDC, 0xDC, 0xAA], [0xA1, 0xA1, 0x75]),
        ("parameter name", [0x9C, 0xDC, 0xFE], [0x6A, 0xA1, 0xC1]),
    ];
    let [red, green, blue, _] = colors.editor_surface.to_rgba().to_be_bytes();

    // Assert
    let opacity = f64::from(colors.faded_text_opacity) / 255.0;
    assert!((opacity - 0.67).abs() < 0.002, "THEMEDARK-550: {opacity}");
    for (kind, usual, faded) in measured {
        for ((channel, behind), expected) in usual.into_iter().zip([red, green, blue]).zip(faded) {
            let drawn = f64::from(channel) * opacity + f64::from(behind) * (1.0 - opacity);
            assert!((drawn - f64::from(expected)).abs() < 13.5, "{kind}: {drawn} is far from {expected}");
        }
    }
}

/// Covers THEMEDARK-280: the icon of an item that was cut is drawn at half its opacity.
#[test]
fn dark_theme_when_an_item_was_cut_should_draw_its_icon_half_see_through() {
    // Act
    let opacity = f64::from(dark_theme().colors.cut_icon_opacity) / 255.0;

    // Assert
    assert!((opacity - 0.5).abs() < 0.01, "THEMEDARK-280: {opacity}");
}

/// Covers DIAG-024 and THEMEDARK-590 to THEMEDARK-592: the wavy lines have the colors of their severities.
#[test]
fn dark_theme_when_called_should_have_the_colors_of_the_lines_under_diagnostics() {
    let colors = dark_theme().colors;

    assert_eq!(colors.error_line, ThemeColor::rgb(0xFB, 0x3E, 0x37), "THEMEDARK-590");
    assert_eq!(colors.warning_line, ThemeColor::rgb(0x95, 0xDA, 0x7C), "THEMEDARK-591");
    assert_eq!(colors.message_line, ThemeColor::rgb(0x51, 0xB4, 0xFF), "THEMEDARK-592");
    assert_eq!(colors.scroll_bar_message_mark, ThemeColor::rgb(0xA5, 0xA5, 0xA5), "THEMEDARK-593");
}

/// Covers COMPARE-030: the colors of a comparison, each role its own token.
#[test]
fn dark_theme_when_called_should_color_a_comparison_as_specified() {
    // Arrange
    let rgb = ThemeColor::rgb;

    // Act
    let colors = dark_theme().colors;

    // Assert
    assert_eq!((colors.comparison_removed_line, colors.comparison_removed_line_with_words), (rgb(0x3C, 0x00, 0x00), rgb(0x2D, 0x00, 0x00)));
    assert_eq!((colors.comparison_removed_word, colors.comparison_removed_word_border), (rgb(0x3C, 0x00, 0x00), rgb(0xFF, 0x66, 0x66)));
    assert_eq!((colors.comparison_added_line, colors.comparison_added_line_with_words), (rgb(0x26, 0x5E, 0x4D), rgb(0x15, 0x35, 0x2C)));
    assert_eq!((colors.comparison_added_word, colors.comparison_added_word_border), (rgb(0x26, 0x5E, 0x4D), rgb(0x76, 0x92, 0x3C)));
    assert_eq!((colors.comparison_filler_line, colors.comparison_sign), (rgb(0x41, 0x3F, 0x41), rgb(0xDC, 0xDC, 0xDC)));
}

/// Covers MERGEEDITOR-023, MERGEEDITOR-026 and THEMEDARK-303: the colors of the merge editor.
#[test]
fn dark_theme_when_called_should_color_a_merge_as_specified() {
    // Arrange
    let rgb = ThemeColor::rgb;

    // Act
    let colors = dark_theme().colors;

    // Assert
    assert_eq!(
        (colors.merge_open_line, colors.merge_open_word, colors.merge_open_result),
        (rgb(0x5E, 0x2A, 0x23), rgb(0x92, 0x43, 0x39), rgb(0x85, 0x3D, 0x34))
    );
    assert_eq!((colors.merge_taken_line, colors.merge_taken_word), (rgb(0x21, 0x5D, 0x4A), rgb(0x25, 0x69, 0x54)));
    assert_eq!((colors.merge_left_out_text, colors.merge_left_out_word), (rgb(0xA4, 0xA5, 0xA4), rgb(0x67, 0x37, 0x30)));
    assert_eq!((colors.merge_equal_line, colors.merge_open_bracket), (rgb(0x16, 0x3F, 0x32), rgb(0x7F, 0x1F, 0x1F)));
    let hatches = (colors.merge_open_hatch, colors.merge_decided_hatch, colors.merge_taken_hatch);
    assert_eq!(hatches, (rgb(0x82, 0x22, 0x22), rgb(0x7B, 0x7B, 0x7B), rgb(0x6A, 0x79, 0x4C)));
    assert_eq!((colors.merge_box_border, colors.merge_box_fill), (rgb(0xE1, 0xE1, 0xE1), rgb(0x2C, 0x2C, 0x2F)));
    assert_eq!((colors.merge_counts_button, colors.merge_conflict_bar), (rgb(0x3F, 0x3F, 0x46), rgb(0x43, 0x35, 0x19)));
}

/// Covers MERGEEDITOR-015, MERGEEDITOR-021 and MERGEEDITOR-030: the sizes of the merge editor.
#[test]
fn dark_theme_when_called_should_size_a_merge_as_specified() {
    // Act
    let metrics = dark_theme().metrics;

    // Assert
    assert!(metrics.merge_block_box < metrics.merge_heading_box && metrics.merge_block_box < metrics.merge_box_strip_width, "MERGEEDITOR-030");
    assert!(metrics.merge_heading_box < metrics.merge_heading_height && metrics.merge_heading_height < metrics.merge_toolbar_height);
    assert!(metrics.merge_splitter_width < metrics.splitter_width, "MERGEEDITOR-015: thinner than other splitters");
    assert!(metrics.merge_counts_button_width > metrics.toolbar_button_width, "MERGEEDITOR-021");
}

/// Covers COMPARE-010, COMPARE-031, COMPARE-032, COMPARE-033 and COMPARE-044: the sizes of a comparison.
#[test]
fn dark_theme_when_called_should_size_a_comparison_as_specified() {
    // Act
    let metrics = dark_theme().metrics;

    // Assert
    assert!(metrics.comparison_sign_strip_width < metrics.editor_line_height, "COMPARE-031: a narrow strip");
    assert!(metrics.comparison_word_border_width.get() * 2.0 < metrics.comparison_sign_strip_width.get(), "COMPARE-032");
    assert!(metrics.comparison_filler_line_width < metrics.comparison_filler_line_distance, "COMPARE-033: lines with room between them");
    assert!(metrics.comparison_smallest_side_width > metrics.comparison_names_height, "COMPARE-044");
    assert!(metrics.comparison_upper_line_height > metrics.editor_line_height && metrics.comparison_names_height > metrics.editor_line_height, "COMPARE-010");
}

/// Covers COMPARE-092: the columns, their marks and the frame of the overview margin can be told apart, and both columns have room in the margin.
#[test]
fn dark_theme_when_called_should_have_room_for_both_columns_of_the_overview_margin() {
    // Act
    let theme = dark_theme();

    // Assert
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let drawn = [
        colors.comparison_overview_background,
        colors.comparison_overview_column,
        colors.comparison_overview_removed_mark,
        colors.comparison_overview_added_mark,
        colors.comparison_overview_frame,
    ];
    for (index, color) in drawn.iter().enumerate() {
        assert!(!drawn[..index].contains(color), "color {index} is that of another part");
    }
    let taken = 2.0 * metrics.comparison_overview_column_width.get() + 3.0 * metrics.comparison_overview_column_gap.get();
    assert!(taken <= metrics.comparison_overview_width.get());
    assert!(metrics.comparison_overview_frame_room < metrics.comparison_overview_column_gap, "the frame is inside the margin");
    assert!(metrics.comparison_overview_frame_height.get() >= 2.0 * metrics.comparison_overview_frame_radius.get(), "its corners have room");
}

/// Covers COMPARE-035: plain text is readable on every fill of a comparison, with a contrast of at least 4.5 to 1.
#[test]
fn dark_theme_when_called_should_keep_plain_text_readable_on_each_fill_of_a_comparison() {
    // Act
    let colors = dark_theme().colors;

    // Assert
    let fills = [
        colors.comparison_removed_line,
        colors.comparison_removed_line_with_words,
        colors.comparison_removed_word,
        colors.comparison_added_line,
        colors.comparison_added_line_with_words,
        colors.comparison_added_word,
    ];
    for (index, fill) in fills.into_iter().enumerate() {
        let actual = contrast(colors.editor_text, fill);
        assert!(actual >= 4.5, "fill {index}: {actual:.2}");
    }
}

/// Covers NUGET-006, NUGET-010, NUGET-012 and THEMEDARK-800 to THEMEDARK-802: the parts of a row stand beside each other, both versions fit into it, and what
/// has to stand out does.
#[test]
fn dark_theme_when_called_should_give_the_packages_window_room_and_contrast() {
    // Act
    let theme = dark_theme();
    let (metrics, colors) = (theme.metrics, theme.colors);

    // Assert
    assert!(metrics.packages_icon_left.get() + metrics.packages_icon_size.get() < metrics.packages_text_left.get());
    assert!(metrics.packages_check_box_left.get() + metrics.check_box_width.get() < metrics.packages_icon_left.get());
    assert!(metrics.packages_version_height.get() * 2.0 + metrics.packages_control_gap.get() < metrics.packages_row_height.get());
    assert!(metrics.packages_list_fraction > 0.5 && metrics.packages_list_fraction < 1.0, "the list is wider than the details");
    assert!(metrics.packages_large_text_heading > metrics.packages_middle_text_heading);
    assert!(metrics.packages_middle_text_heading > metrics.packages_small_text_heading);
    assert!(colors.packages_row_fill.brightness() > colors.tool_window_background.brightness());
    assert!(colors.packages_code_fill.brightness() > colors.tool_window_background.brightness());
    assert!(contrast(colors.packages_badge_text, colors.packages_badge_fill) >= 4.0);
}

/// Covers MEMPROF-090: what lies beside the selected stretch lets the graph show through and is darker than everything in it, so that it darkens it.
#[test]
fn dark_theme_when_called_should_darken_the_time_beside_a_stretch() {
    // Act
    let colors = dark_theme().colors;

    // Assert
    let cover = colors.memory_profiler_cover;
    assert!((1..0xFF).contains(&(cover.to_rgba() & 0xFF)), "{cover:?}");
    for (index, area) in colors.memory_profiler_areas.into_iter().chain([colors.memory_profiler_sum]).enumerate() {
        assert!(cover.brightness() < area.brightness(), "area {index}");
    }
}

/// Covers MEMPROF-154: where the parts of a view stand side by side, each has room for the names, and a list below rings has room for some rows.
#[test]
fn dark_theme_when_called_should_give_names_room_in_the_memory_profiler() {
    // Act
    let metrics = dark_theme().metrics;

    // Assert
    let names = metrics.memory_profiler_name_column_minimum_width.get();
    for share in [metrics.memory_profiler_chart_fraction, metrics.memory_profiler_groups_fraction] {
        assert!(metrics.memory_profiler_side_by_side_width.get() * share.min(1.0 - share) > names, "{share}");
    }
    assert!(metrics.memory_profiler_list_minimum_height.get() > metrics.tree_row_height.get() * 3.0);
}

/// Covers QUICKACT-002 and QUICKACT-004.
#[test]
fn dark_theme_when_called_should_give_the_quick_actions_their_glyph_beside_the_outlining() {
    // Act
    let theme = dark_theme();
    let (metrics, colors) = (theme.metrics, theme.colors);

    // Assert
    assert!(metrics.editor_quick_action_box_width.get() > metrics.editor_quick_action_box_height.get(), "the frame has room for the arrow");
    assert!(metrics.editor_quick_action_box_height.get() > metrics.icon_size.get(), "the glyph fits into its frame");
    assert!(metrics.editor_quick_action_distance.get() > metrics.editor_outlining_margin.get(), "the glyph is left of the outlining");
    assert!(colors.quick_action_border.brightness() > colors.menu_fill.brightness());
}

/// Covers QUICKACT-010: the arrow fits into a row of the menu, its frame is seen on the selected row, and the code of a preview has room for its signs.
#[test]
fn dark_theme_when_called_should_give_the_preview_of_a_quick_action_its_room() {
    // Act
    let theme = dark_theme();
    let (metrics, colors) = (theme.metrics, theme.colors);

    // Assert
    assert!(metrics.quick_action_arrow_size.get() < metrics.quick_action_menu_row_height.get() + metrics.icon_size.get(), "the arrow belongs to one row");
    assert!(metrics.quick_action_preview_code_left.get() > metrics.quick_action_preview_code_inset.get(), "the signs are left of the code");
    assert!(metrics.quick_action_preview_least_width.get() > metrics.quick_action_preview_code_left.get());
    assert!(colors.quick_action_arrow_border.brightness() > colors.menu_fill.brightness());
    assert!(colors.quick_action_heading_line.brightness() > colors.menu_fill.brightness());
}

/// Covers QUICKACT-011: a changed place stands out from the text around it by its ground and its frame, and the parts fit into the smallest dialog.
#[test]
fn dark_theme_when_changes_are_previewed_should_tell_the_changed_places_apart() {
    // Act
    let theme = dark_theme();
    let (metrics, colors) = (theme.metrics, theme.colors);

    // Assert
    assert_ne!(colors.previewed_change_fill, colors.editor_surface);
    assert!(colors.previewed_change_border.brightness() > colors.previewed_change_fill.brightness());
    let buttons = metrics.previewed_changes_button_width.get() * 2.0 + metrics.previewed_changes_button_gap.get() + metrics.previewed_changes_inset.get() * 2.0;
    assert!(buttons < metrics.previewed_changes_minimum_width.get());
    assert!(metrics.previewed_changes_minimum_width.get() < metrics.previewed_changes_width.get());
    assert!(metrics.previewed_changes_tree_height.get() < metrics.previewed_changes_minimum_height.get());
    assert!(metrics.previewed_changes_minimum_height.get() < metrics.previewed_changes_height.get());
}

/// Covers PROJPROP-002 to PROJPROP-004 and PROJPROP-020 to PROJPROP-023: the parts of the page with the properties of a project fit into each other, and
/// what is marked stands out from the ground.
#[test]
fn dark_theme_when_called_should_give_the_properties_of_a_project_their_room() {
    // Act
    let theme = dark_theme();
    let (metrics, colors) = (theme.metrics, theme.colors);

    // Assert
    assert!(metrics.project_properties_section_indent.get() > 0.0, "sections stand below their category");
    assert!(metrics.project_properties_section_height.get() < metrics.project_properties_category_height.get());
    assert!(metrics.project_properties_several_lines_height.get() > metrics.project_properties_text_box_height.get());
    assert!(metrics.project_properties_description_width.get() > metrics.project_properties_box_width.get());
    assert!(metrics.project_properties_result_bar_width.get() > metrics.project_properties_set_bar_width.get());
    assert!(metrics.project_properties_using_row_height.get() > metrics.project_properties_text_box_height.get(), "the lines of the table stand apart");
    assert!(metrics.project_properties_using_width.get() > metrics.project_properties_using_alias_width.get());
    assert!(colors.project_properties_row_hover_fill.brightness() > colors.editor_surface.brightness());
    assert!(colors.project_properties_chosen_section_fill.brightness() > colors.project_properties_row_hover_fill.brightness());
    assert_ne!(colors.project_properties_set_bar, colors.project_properties_result_bar);
}
