//! Unit tests for the Dark theme's values.

use rustide_syntax::Classification;

use crate::{ThemeColor, dark_theme::dark_theme};

/// Plain code text (THEMEDARK-070).
const PLAIN_CODE_TEXT: ThemeColor = ThemeColor::rgb(0xDC, 0xDC, 0xDC);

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
