//! The Dark theme's values, from the measurements in `specs/theme/dark.md`, `specs/shell/main-window.md`,
//! `specs/shell/menu-bar.md` and the Solution Explorer specs.

use crate::{ClassificationStyle, ClassificationStyles, LogicalPixels, Theme, ThemeColor, ThemeColors, ThemeFonts, ThemeMetrics};

/// Returns the Dark theme.
pub(crate) fn dark_theme() -> Theme {
    Theme {
        name: "Dark",
        colors: dark_colors(),
        metrics: dark_metrics(),
        classification_styles: dark_classification_styles(),
        fonts: ThemeFonts {
            user_interface_family: "Segoe UI",
            user_interface_size: LogicalPixels::new(12.0),
            active_document_tab_weight: 700.0,
            editor_family: "Cascadia Mono",
            editor_fallback_families: &["Consolas", "DejaVu Sans Mono", "Menlo"],
            editor_size: LogicalPixels::new(13.0),
            dialog_heading_size: LogicalPixels::new(24.0),
            dialog_subheading_size: LogicalPixels::new(20.0),
            reference_hint_size: LogicalPixels::new(9.75),
            line_note_size: LogicalPixels::new(12.0), // THEMEDARK-620
        },
    }
}

/// Returns the Dark theme's colors.
#[expect(clippy::too_many_lines, reason = "the function is one struct literal, a line per color the theme defines")]
const fn dark_colors() -> ThemeColors {
    ThemeColors {
        frame_background: ThemeColor::rgb(0x1F, 0x1F, 0x1F),
        tool_window_background: ThemeColor::rgb(0x1F, 0x1F, 0x1F),
        pane_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        splitter_pressed: ThemeColor::rgb(0x0F, 0x0F, 0x0F),                   // THEMEDARK-540
        splitter_line: ThemeColor::rgba(0x00, 0x00, 0x00, 0x80),               // THEMEDARK-541
        slid_out_left_splitter_line: ThemeColor::rgba(0x00, 0x00, 0x00, 0x40), // THEMEDARK-541
        accent: ThemeColor::rgb(0x71, 0x60, 0xE8),
        grip_dots: ThemeColor::rgb(0x66, 0x66, 0x66),
        text_primary: ThemeColor::rgb(0xFA, 0xFA, 0xFA),
        text_secondary: ThemeColor::rgb(0xD6, 0xD6, 0xD6),
        text_dim: ThemeColor::rgb(0xB2, 0xB2, 0xB2),
        text_disabled: ThemeColor::rgb(0x5C, 0x5C, 0x5C),
        separator: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        toolbar_checked_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        toolbar_checked_hover_fill: ThemeColor::rgb(0x33, 0x33, 0x33),
        toolbar_pressed_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        search_box_fill: ThemeColor::rgb(0x38, 0x38, 0x38),
        search_box_border: ThemeColor::rgb(0x42, 0x42, 0x42),
        search_box_hover_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        search_box_focused_fill: ThemeColor::rgb(0x1F, 0x1F, 0x1F),
        search_box_focused_border: ThemeColor::rgb(0x99, 0x99, 0x99),
        search_box_with_text_fill: ThemeColor::rgb(0x1F, 0x1F, 0x1F),
        search_box_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),
        search_box_caret: ThemeColor::rgb(0xFA, 0xFA, 0xFA),
        search_box_selection_fill: ThemeColor::rgb(0x00, 0x6C, 0xBE),
        search_match_fill: ThemeColor::rgb(0x00, 0x6C, 0xBE),
        found_name_fill: ThemeColor::rgb(0x0E, 0x45, 0x83), // FINDREF-008
        search_option_heading: ThemeColor::rgb(0xD6, 0xD6, 0xD6),
        search_option_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),
        check_box_fill: ThemeColor::rgb(0xFF, 0xFF, 0xFF),
        check_box_border: ThemeColor::rgb(0x70, 0x70, 0x70),
        check_box_hover_fill: ThemeColor::rgb(0xF3, 0xF9, 0xFF),
        check_box_hover_border: ThemeColor::rgb(0x55, 0x93, 0xFF),
        // specs/shell/new-project.md, Measurements.
        go_to_all_fill: ThemeColor::rgb(0x24, 0x24, 0x24),
        go_to_all_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        go_to_all_row_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        go_to_all_selected_row_border: ThemeColor::rgb(0x99, 0x99, 0x99),
        wide_dialog_fill: ThemeColor::rgb(0x1F, 0x1F, 0x1F),
        card_list_fill: ThemeColor::rgb(0x24, 0x24, 0x24),
        card_unfocused_selection_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        card_label_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        project_dialog_wrong_box: ThemeColor::rgb(0xFF, 0x99, 0xA4),
        unfocused_selection_fill: ThemeColor::rgb(0x38, 0x38, 0x38),
        drop_target_fill: ThemeColor::rgb(0x40, 0x35, 0x82),
        highlight_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        highlight_border: ThemeColor::rgb(0x70, 0x70, 0x70),
        menu_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        menu_border: ThemeColor::rgb(0x42, 0x42, 0x42),
        menu_shadow: ThemeColor::rgb(0x16, 0x16, 0x16),
        titled_menu_border: ThemeColor::rgb(0xAC, 0xAC, 0xAC),            // THEMEDARK-811
        titled_menu_side_fill: ThemeColor::rgb(0x42, 0x42, 0x42),         // THEMEDARK-811
        quick_action_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),           // QUICKACT-004
        quick_action_arrow_border: ThemeColor::rgb(0x64, 0x56, 0xBF),     // QUICKACT-010
        quick_action_heading_line: ThemeColor::rgb(0xA0, 0xA0, 0xA0),     // QUICKACT-010
        previewed_change_fill: ThemeColor::rgb(0x1A, 0x1A, 0x3A),         // QUICKACT-011
        previewed_change_border: ThemeColor::rgb(0x64, 0x64, 0x64),       // QUICKACT-011
        inheritance_menu_heading_fill: ThemeColor::rgb(0x33, 0x33, 0x33), // THEMEDARK-334
        inheritance_menu_scroll_arrow: ThemeColor::rgb(0x99, 0x99, 0x99), // THEMEDARK-334
        scroll_bar_track: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        scroll_bar_thumb: ThemeColor::rgb(0x4D, 0x4D, 0x4D),
        scroll_bar_thumb_lit: ThemeColor::rgb(0x99, 0x99, 0x99),      // THEMEDARK-813
        scroll_bar_arrow: ThemeColor::rgb(0x99, 0x99, 0x99),          // THEMEDARK-017
        scroll_bar_arrow_lit: ThemeColor::rgb(0x1F, 0x1F, 0x1F),      // THEMEDARK-812
        scroll_bar_arrow_lit_fill: ThemeColor::rgb(0x99, 0x99, 0x99), // THEMEDARK-812
        scroll_bar_corner: ThemeColor::rgb(0x66, 0x66, 0x66),         // THEMEDARK-126
        badge_fill: ThemeColor::rgb(0x42, 0x42, 0x42),
        status_bar_fill: ThemeColor::rgb(0x42, 0x42, 0x42),
        status_bar_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),
        status_bar_item_hover_fill: ThemeColor::rgb(0x54, 0x54, 0x54), // THEMEDARK-301
        status_bar_progress_filled: ThemeColor::rgb(0x06, 0xB0, 0x25), // THEMEDARK-219
        status_bar_progress_rest: ThemeColor::rgb(0xE6, 0xE6, 0xE6),   // THEMEDARK-219
        status_bar_progress_border: ThemeColor::rgb(0xBC, 0xBC, 0xBC), // THEMEDARK-219
        options_new_mark: ThemeColor::rgb(0xFF, 0xE3, 0x9E),           // THEMEDARK-244
        options_wrong_input_border: ThemeColor::rgb(0xFF, 0xE3, 0x9E), // THEMEDARK-244
        options_list_tool_wash: ThemeColor::rgba(0x24, 0x24, 0x24, 0xA0),
        status_bar_warning_dot: ThemeColor::rgb(0xFF, 0xE3, 0x9E), // THEMEDARK-247
        editor_surface: ThemeColor::rgb(0x1E, 0x1E, 0x1E),
        auto_hide_bar: ThemeColor::rgb(0x38, 0x38, 0x38),
        // The plates let 40% and 60% of what is below them shine through, and with a target on them 12% and 30%.
        dock_target_fill: ThemeColor::rgba(0x20, 0x20, 0x20, 0xB3),
        dock_target_border: ThemeColor::rgb(0x35, 0x35, 0x35),
        dock_target_glyph: ThemeColor::rgb(0xA0, 0xA0, 0xA0),
        dock_plate_fill: ThemeColor::rgba(0x1E, 0x1E, 0x1E, 0x99),
        dock_plate_border: ThemeColor::rgb(0x33, 0x33, 0x33),
        edge_target_fill: ThemeColor::rgba(0x20, 0x20, 0x20, 0x80),
        edge_target_border: ThemeColor::rgb(0x34, 0x34, 0x34),
        edge_plate_fill: ThemeColor::rgba(0x1E, 0x1E, 0x1E, 0x66),
        edge_plate_border: ThemeColor::rgb(0x2D, 0x2D, 0x2D),
        drop_preview_fill: ThemeColor::rgba(0x71, 0x60, 0xE8, 0x60),
        drop_preview_border: ThemeColor::rgb(0x40, 0x40, 0x40),
        document_tab_lavender: ThemeColor::rgb(0x91, 0x83, 0xEE),
        document_tab_gold: ThemeColor::rgb(0xD0, 0xB1, 0x32),
        document_tab_cyan: ThemeColor::rgb(0x31, 0xB0, 0xCD),
        document_tab_burgundy: ThemeColor::rgb(0xCE, 0x64, 0x69),
        document_tab_green: ThemeColor::rgb(0x6B, 0xA0, 0x2B),
        document_tab_brown: ThemeColor::rgb(0xBC, 0x8F, 0x6F),
        document_tab_royal_blue: ThemeColor::rgb(0x5B, 0xB2, 0xFA),
        document_tab_pumpkin: ThemeColor::rgb(0xD6, 0x75, 0x40),
        document_tab_gray: ThemeColor::rgb(0xBD, 0xBD, 0xBD),
        document_tab_volt: ThemeColor::rgb(0xCA, 0xCD, 0x38),
        document_tab_teal: ThemeColor::rgb(0x2A, 0xA0, 0xA4),
        document_tab_magenta: ThemeColor::rgb(0xD9, 0x57, 0xA7),
        document_tab_pink: ThemeColor::rgb(0xE0, 0xA2, 0xA4),
        document_tab_uncolored_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        document_tab_uncolored_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),
        document_tab_inactive: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        document_tab_inactive_text: ThemeColor::rgb(0xB2, 0xB2, 0xB2),
        document_tab_active_text: ThemeColor::rgb(0x00, 0x00, 0x00),
        document_well_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        tab_strip_button_glyph: ThemeColor::rgb(0xD6, 0xD6, 0xD6),
        tab_strip_button_pressed_glyph: ThemeColor::rgb(0x00, 0x00, 0x00),
        tab_strip_button_pressed_fill: ThemeColor::rgb(0xFA, 0xFA, 0xFA),
        document_tab_list_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        document_tab_list_border: ThemeColor::rgb(0x42, 0x42, 0x42),
        document_tab_list_shadow: ThemeColor::rgb(0x16, 0x16, 0x16),
        document_tab_list_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),
        editor_text: ThemeColor::rgb(0xDC, 0xDC, 0xDC),
        faded_text_opacity: 0xAB,
        cut_icon_opacity: 0x80,
        white_space_mark: ThemeColor::rgb(0x5A, 0x5A, 0x5A),
        character_placeholder: ThemeColor::rgb(0xD7, 0xA6, 0x5A),
        error_line: ThemeColor::rgb(0xFB, 0x3E, 0x37),
        warning_line: ThemeColor::rgb(0x95, 0xDA, 0x7C),
        message_line: ThemeColor::rgb(0x51, 0xB4, 0xFF),
        scroll_bar_message_mark: ThemeColor::rgb(0xA5, 0xA5, 0xA5),
        line_number: ThemeColor::rgb(0x8A, 0x8A, 0x8A),
        line_number_current: ThemeColor::rgb(0xE0, 0xE0, 0xE0),
        notes_margin_fill: ThemeColor::rgb(0x38, 0x38, 0x38),       // GITLINK-040
        notes_margin_other_fill: ThemeColor::rgb(0x25, 0x25, 0x26), // GITLINK-040
        notes_margin_caret_fill: ThemeColor::rgb(0x00, 0x7A, 0xCC), // GITLINK-040
        notes_margin_caret_text: ThemeColor::rgb(0xFF, 0xFF, 0xFF),
        indicator_margin: ThemeColor::rgb(0x33, 0x33, 0x33),
        outlining_glyph: ThemeColor::rgb(0xD3, 0xD3, 0xD3),
        outlining_line: ThemeColor::rgb(0x54, 0x54, 0x54),
        reference_hint_text: ThemeColor::rgb(0x99, 0x99, 0x99), // REFHINT-003
        reference_list_fill: ThemeColor::rgb(0x42, 0x42, 0x45), // REFHINT-053
        reference_list_border: ThemeColor::rgb(0x92, 0xCA, 0xF4),
        structure_guide: ThemeColor::rgb(0x67, 0x67, 0x67),
        caret_line_border: ThemeColor::rgb(0x46, 0x46, 0x46),
        selection_fill: ThemeColor::rgb(0x26, 0x4F, 0x78),
        caret: ThemeColor::rgb(0xDC, 0xDC, 0xDC),
        overwrite_caret: ThemeColor::rgba(0xDC, 0xDC, 0xDC, 0x73), // THEMEDARK-580
        collapsed_row_fill: ThemeColor::rgb(0x23, 0x23, 0x23),
        collapsed_box_border: ThemeColor::rgb(0x74, 0x74, 0x74),
        collapsed_box_text: ThemeColor::rgb(0x80, 0x80, 0x80),
        change_mark: ThemeColor::rgb(0xD0, 0xB1, 0x32),                 // THEMEDARK-059
        change_mark_saved: ThemeColor::rgb(0x10, 0x7C, 0x10),           // THEMEDARK-059
        change_mark_added: ThemeColor::rgb(0x10, 0x7C, 0x10),           // THEMEDARK-291
        change_mark_changed: ThemeColor::rgb(0x00, 0x78, 0xD4),         // THEMEDARK-291
        change_mark_changed_stripes: ThemeColor::rgb(0x1C, 0x26, 0x2D), // THEMEDARK-291
        change_mark_deleted: ThemeColor::rgb(0xDF, 0x62, 0x62),         // THEMEDARK-291
        // COMPARE-030
        comparison_removed_line: ThemeColor::rgb(0x3C, 0x00, 0x00),
        comparison_removed_line_with_words: ThemeColor::rgb(0x2D, 0x00, 0x00),
        comparison_removed_word: ThemeColor::rgb(0x3C, 0x00, 0x00),
        comparison_removed_word_border: ThemeColor::rgb(0xFF, 0x66, 0x66),
        comparison_added_line: ThemeColor::rgb(0x26, 0x5E, 0x4D),
        comparison_added_line_with_words: ThemeColor::rgb(0x15, 0x35, 0x2C),
        comparison_added_word: ThemeColor::rgb(0x26, 0x5E, 0x4D),
        comparison_added_word_border: ThemeColor::rgb(0x76, 0x92, 0x3C),
        comparison_filler_line: ThemeColor::rgb(0x41, 0x3F, 0x41),
        merge_open_line: ThemeColor::rgb(0x5E, 0x2A, 0x23),
        merge_open_word: ThemeColor::rgb(0x92, 0x43, 0x39),
        merge_open_result: ThemeColor::rgb(0x85, 0x3D, 0x34),
        merge_taken_line: ThemeColor::rgb(0x21, 0x5D, 0x4A),
        merge_taken_word: ThemeColor::rgb(0x25, 0x69, 0x54),
        merge_left_out_text: ThemeColor::rgb(0xA4, 0xA5, 0xA4),
        merge_left_out_word: ThemeColor::rgb(0x67, 0x37, 0x30),
        merge_equal_line: ThemeColor::rgb(0x16, 0x3F, 0x32),
        merge_block_border: ThemeColor::rgb(0x8B, 0xBA, 0xE0),
        merge_open_hatch: ThemeColor::rgb(0x82, 0x22, 0x22),
        merge_decided_hatch: ThemeColor::rgb(0x7B, 0x7B, 0x7B),
        merge_taken_hatch: ThemeColor::rgb(0x6A, 0x79, 0x4C),
        merge_open_bracket: ThemeColor::rgb(0x7F, 0x1F, 0x1F),
        merge_box_border: ThemeColor::rgb(0xE1, 0xE1, 0xE1),
        merge_box_fill: ThemeColor::rgb(0x2C, 0x2C, 0x2F),
        merge_counts_button: ThemeColor::rgb(0x3F, 0x3F, 0x46),
        merge_conflict_bar: ThemeColor::rgb(0x43, 0x35, 0x19),
        comparison_sign: ThemeColor::rgb(0xDC, 0xDC, 0xDC),
        comparison_removed_scroll_mark: ThemeColor::rgba(0x3C, 0x00, 0x00, 0x59), // COMPARE-039, the line's fill at 35%
        comparison_removed_scroll_mark_border: ThemeColor::rgba(0xFF, 0x66, 0x66, 0x80), // COMPARE-039, the words' border at 50%
        comparison_added_scroll_mark: ThemeColor::rgba(0x26, 0x5E, 0x4D, 0x59),
        comparison_added_scroll_mark_border: ThemeColor::rgba(0x76, 0x92, 0x3C, 0x80),
        comparison_overview_background: ThemeColor::rgb(0x1E, 0x1E, 0x1E),
        comparison_overview_column: ThemeColor::rgb(0x25, 0x29, 0x25),
        comparison_overview_removed_mark: ThemeColor::rgb(0xFF, 0x66, 0x66),
        comparison_overview_added_mark: ThemeColor::rgb(0x76, 0x92, 0x3C),
        comparison_overview_frame: ThemeColor::rgb(0x42, 0x40, 0x42),
        editor_bottom_bar: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        zoom_box_fill: ThemeColor::rgb(0x38, 0x38, 0x38),
        zoom_box_border: ThemeColor::rgb(0x42, 0x42, 0x42),
        editor_bottom_bar_text: ThemeColor::rgb(0xF6, 0xF6, 0xF6),
        scroll_bar_caret_mark: ThemeColor::rgb(0xDC, 0xDC, 0xDC),
        find_match: ThemeColor::rgba(0x77, 0x38, 0x00, 0xCC),              // THEMEDARK-324, 80% of 255
        find_match_scroll_bar: ThemeColor::rgb(0x77, 0x38, 0x00),          // THEMEDARK-325
        coverage_covered: ThemeColor::rgb(0x10, 0x87, 0x18),               // THEMEDARK-260
        coverage_partially_covered: ThemeColor::rgb(0xFF, 0xA5, 0x00),     // THEMEDARK-260
        coverage_uncovered: ThemeColor::rgb(0xF4, 0x4B, 0x56),             // THEMEDARK-260
        coverage_changed: ThemeColor::rgb(0xB5, 0x83, 0x5A),               // THEMEDARK-260
        coverage_new: ThemeColor::rgb(0xC7, 0x7D, 0xDB),                   // THEMEDARK-260
        coverage_not_included: ThemeColor::rgb(0x99, 0x99, 0x99),          // THEMEDARK-260
        find_match_selected: ThemeColor::rgb(0x26, 0x4F, 0x78),            // THEMEDARK-326
        symbol_definition: ThemeColor::rgb(0x40, 0x6F, 0x11),              // THEMEDARK-329
        symbol_definition_border: ThemeColor::rgb(0x7C, 0x97, 0x61),       // THEMEDARK-329
        symbol_reference: ThemeColor::rgb(0x11, 0x3D, 0x6F),               // THEMEDARK-330
        symbol_reference_border: ThemeColor::rgb(0x53, 0x72, 0x94),        // THEMEDARK-330
        selected_text_match: ThemeColor::rgba(0x3D, 0x3D, 0x3D, 0xCC),     // THEMEDARK-331, 80% of 255
        selected_text_match_scroll_bar: ThemeColor::rgb(0xB2, 0xB2, 0xB2), // THEMEDARK-332
        matching_bracket: ThemeColor::rgb(0x4B, 0x4B, 0x4B),               // THEMEDARK-562
        matching_bracket_border: ThemeColor::rgb(0x8C, 0x8C, 0x8C),        // THEMEDARK-562
        // THEMEDARK-563
        bracket_levels: [
            ThemeColor::rgb(0xFF, 0xC8, 0x3D),
            ThemeColor::rgb(0xE0, 0x60, 0xFF),
            ThemeColor::rgb(0x7C, 0xE0, 0x3A),
            ThemeColor::rgb(0x00, 0xD7, 0xFF),
        ],
        output_find_match: ThemeColor::rgb(0x9E, 0x72, 0x25),                   // QUICKFIND-036
        output_find_match_selected: ThemeColor::rgb(0x0E, 0x2E, 0x66),          // QUICKFIND-036, chosen so that the text can be read
        searched_area: ThemeColor::rgba(0x0F, 0x20, 0x2D, 0xCC),                // THEMEDARK-328, 80% of 255
        searched_area_border: ThemeColor::rgb(0x81, 0x85, 0x8D),                // THEMEDARK-328
        find_box_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),                       // THEMEDARK-320
        find_box_border: ThemeColor::rgb(0x42, 0x42, 0x42),                     // THEMEDARK-320
        find_box_focus_line: ThemeColor::rgb(0x71, 0x60, 0xE8),                 // THEMEDARK-320
        find_box_glyph: ThemeColor::rgb(0xD6, 0xD6, 0xD6),                      // THEMEDARK-320, THEMEDARK-327
        find_box_hover_fill: ThemeColor::rgb(0x33, 0x33, 0x33),                 // THEMEDARK-320
        find_box_option_frame: ThemeColor::rgb(0x70, 0x70, 0x70),               // THEMEDARK-321
        find_box_text_fill: ThemeColor::rgb(0x1F, 0x1F, 0x1F),                  // THEMEDARK-322
        find_box_wrong_border: ThemeColor::rgb(0xFF, 0x99, 0xA4),               // THEMEDARK-327
        find_box_text_open_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),             // THEMEDARK-322
        find_box_new_text_fill: ThemeColor::rgb(0x38, 0x38, 0x38),              // THEMEDARK-322
        find_box_new_text_border: ThemeColor::rgb(0x42, 0x42, 0x42),            // THEMEDARK-322
        find_box_new_text_hint: ThemeColor::rgb(0xD6, 0xD6, 0xD6),              // THEMEDARK-322
        find_box_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),                       // THEMEDARK-322
        find_box_heading: ThemeColor::rgb(0xD6, 0xD6, 0xD6),                    // measured
        find_box_place_open_fill: ThemeColor::rgb(0x33, 0x33, 0x33),            // THEMEDARK-323
        find_box_place_open_arrow_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),      // THEMEDARK-323
        find_box_place_list_border: ThemeColor::rgb(0x70, 0x70, 0x70),          // THEMEDARK-323
        find_box_chosen_place_fill: ThemeColor::rgb(0x1A, 0x1A, 0x1A),          // THEMEDARK-323
        completion_list_fill: ThemeColor::rgb(0x1F, 0x1F, 0x1F),                // THEMEDARK-092
        completion_list_border: ThemeColor::rgb(0x2E, 0x2E, 0x2E),              // THEMEDARK-093
        completion_filter_bar_line: ThemeColor::rgb(0x2E, 0x2E, 0x2E),          // THEMEDARK-093
        completion_expander_separator: ThemeColor::rgb(0x2E, 0x2E, 0x2E),       // THEMEDARK-093
        completion_typed_text_line: ThemeColor::rgb(0x2E, 0x2E, 0x2E),          // THEMEDARK-093
        completion_selected_row_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),        // THEMEDARK-094
        completion_soft_selection_outline: ThemeColor::rgb(0x3D, 0x3D, 0x3D),   // THEMEDARK-094
        completion_item_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),                // THEMEDARK-095
        completion_secondary_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),           // THEMEDARK-095
        completion_selected_item_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),       // THEMEDARK-096
        completion_filter_button_on_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),    // THEMEDARK-097
        completion_expander_on_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),         // THEMEDARK-097
        completion_filter_button_hover_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D), // THEMEDARK-097
        completion_filter_button_dimmed: ThemeColor::rgb(0x4E, 0x4E, 0x4E),     // THEMEDARK-098
        completion_description_fill: ThemeColor::rgb(0x42, 0x42, 0x42),         // THEMEDARK-099
        completion_description_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),       // THEMEDARK-100
        completion_description_text: ThemeColor::rgb(0xF1, 0xF1, 0xF1),         // THEMEDARK-101
        parameter_info_fill: ThemeColor::rgb(0x42, 0x42, 0x42),                 // THEMEDARK-790
        parameter_info_border: ThemeColor::rgb(0x39, 0x39, 0x39),               // THEMEDARK-790
        parameter_info_text: ThemeColor::rgb(0xF1, 0xF1, 0xF1),                 // THEMEDARK-790
        rename_box_fill: ThemeColor::rgb(0x1F, 0x1F, 0x1F),                     // THEMEDARK-600
        rename_box_border: ThemeColor::rgb(0x39, 0x39, 0x39),                   // THEMEDARK-600
        rename_box_field_border: ThemeColor::rgb(0x7D, 0x7D, 0x7D),             // THEMEDARK-600
        rename_box_check_box_outline: ThemeColor::rgb(0x66, 0x66, 0x66),        // THEMEDARK-600
        renamed_start: ThemeColor::rgb(0x81, 0xC1, 0xCD),                       // THEMEDARK-601
        renamed_start_border: ThemeColor::rgb(0x5E, 0x96, 0xAD),                // THEMEDARK-601
        renamed_place: ThemeColor::rgb(0x53, 0x5B, 0x57),                       // THEMEDARK-601
        renamed_start_typing: ThemeColor::rgb(0xB6, 0xDC, 0xAC),                // THEMEDARK-601
        renamed_place_typing: ThemeColor::rgb(0xAC, 0xD2, 0xBF),                // THEMEDARK-601
        renamed_text: ThemeColor::rgb(0x01, 0x63, 0x01),                        // THEMEDARK-601
        renamed_invalid: ThemeColor::rgb(0x2F, 0x2F, 0x2F),                     // THEMEDARK-601
        renamed_invalid_border: ThemeColor::rgb(0xFF, 0x00, 0x00),              // THEMEDARK-601
        renamed_conflict_border: ThemeColor::rgb(0xFF, 0x00, 0x00),             // THEMEDARK-601
        dialog_border: ThemeColor::rgb(0x70, 0x70, 0x70),                       // THEMEDARK-185
        dialog_title_bar_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),               // THEMEDARK-185
        dialog_fill: ThemeColor::rgb(0x24, 0x24, 0x24),                         // EDITOR-121
        dialog_list_border: ThemeColor::rgb(0x42, 0x42, 0x42),                  // EDITOR-121
        comparison_removed_fill: ThemeColor::rgb(0x4B, 0x25, 0x2B),             // FILECMD-043, our own
        comparison_added_fill: ThemeColor::rgb(0x22, 0x43, 0x2F),               // FILECMD-043, our own
        comparison_gap_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),                 // FILECMD-043, our own
        dialog_button_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),                  // EDITOR-121
        dialog_default_button_fill: ThemeColor::rgb(0x33, 0x33, 0x33),          // EDITOR-121
        dialog_default_button_border: ThemeColor::rgb(0x99, 0x99, 0x99),        // EDITOR-121
        dialog_accent_button_fill: ThemeColor::rgb(0x40, 0x35, 0x82),           // BREAKPOINT-090
        dialog_disabled_button_fill: ThemeColor::rgb(0x33, 0x33, 0x33),         // THEMEDARK-185
        dialog_disabled_button_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),       // THEMEDARK-185
        dialog_disabled_button_text: ThemeColor::rgb(0x5C, 0x5C, 0x5C),         // THEMEDARK-185
        dialog_check_box_outline: ThemeColor::rgb(0x70, 0x70, 0x70),            // THEMEDARK-206
        dialog_check_box_mark: ThemeColor::rgb(0xD6, 0xD6, 0xD6),               // THEMEDARK-206
        dialog_text_box_fill: ThemeColor::rgb(0x33, 0x33, 0x33),                // THEMEDARK-185
        dialog_text_box_border: ThemeColor::rgb(0x6A, 0x6A, 0x75),              // THEMEDARK-185
        wrong_field: ThemeColor::rgb(0xF1, 0xBB, 0xBD),                         // THEMEDARK-302
        focus_outline: ThemeColor::rgb(0x99, 0x99, 0x99),                       // THEMEDARK-245
        options_tree_border: ThemeColor::rgb(0x6A, 0x6A, 0x75),                 // THEMEDARK-241
        options_group_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),                // THEMEDARK-242
        link_text: ThemeColor::rgb(0x83, 0xBE, 0xEB),                           // THEMEDARK-177
        link_disabled_text: ThemeColor::rgb(0x80, 0x80, 0x80),                  // THEMEDARK-177
        // Our own, chosen so that neighbors can be told apart also by whoever sees fewer colors.
        memory_profiler_chart: [
            ThemeColor::rgb(0x33, 0x8C, 0xED),
            ThemeColor::rgb(0xE7, 0x66, 0x24),
            ThemeColor::rgb(0x00, 0xA8, 0x88),
            ThemeColor::rgb(0xD2, 0x8E, 0x05),
            ThemeColor::rgb(0xE2, 0x4D, 0x8B),
        ],
        memory_profiler_areas: [
            ThemeColor::rgb(0x8E, 0x6F, 0xD1),
            ThemeColor::rgb(0x33, 0x8C, 0xED),
            ThemeColor::rgb(0x00, 0xA8, 0x88),
            ThemeColor::rgb(0xD2, 0x8E, 0x05),
            ThemeColor::rgb(0xF0, 0xCF, 0x7A),
            ThemeColor::rgb(0x5C, 0x5C, 0x66),
        ],
        memory_profiler_sum: ThemeColor::rgb(0xDA, 0xDA, 0xDA),
        memory_profiler_collection: ThemeColor::rgb(0xC8, 0xC8, 0xC8),
        memory_profiler_cover: ThemeColor::rgba(0x1F, 0x1F, 0x1F, 0x99),
        memory_profiler_snapshots: [
            ThemeColor::rgb(0xE7, 0x66, 0x24),
            ThemeColor::rgb(0x35, 0xB5, 0xC9),
            ThemeColor::rgb(0xE2, 0x4D, 0x8B),
            ThemeColor::rgb(0x6F, 0xB5, 0x2C),
            ThemeColor::rgb(0x8E, 0x6F, 0xD1),
            ThemeColor::rgb(0xD2, 0x8E, 0x05),
            ThemeColor::rgb(0x33, 0x8C, 0xED),
            ThemeColor::rgb(0x00, 0xA8, 0x88),
        ],
        memory_profiler_survival: [ThemeColor::rgb(0x33, 0x8C, 0xED), ThemeColor::rgb(0x00, 0xA8, 0x88), ThemeColor::rgb(0xE2, 0x4D, 0x8B)],
        memory_profiler_chart_rest: ThemeColor::rgb(0x47, 0x47, 0x47),
        not_implemented_text: ThemeColor::rgb(0xF2, 0x5C, 0x5C),             // THEMEDARK-108
        not_implemented_icon_wash: ThemeColor::rgba(0xF2, 0x5C, 0x5C, 0x8C), // THEMEDARK-109
        toolbar_split_button_divider: ThemeColor::rgb(0x66, 0x66, 0x66),     // THEMEDARK-103
        tooltip_fill: ThemeColor::rgb(0xF1, 0xF2, 0xF7),                     // THEMEDARK-105
        tooltip_border: ThemeColor::rgb(0x76, 0x76, 0x76),                   // THEMEDARK-105
        tooltip_text: ThemeColor::rgb(0x57, 0x57, 0x57),                     // THEMEDARK-105
        tooltip_dark_fill: ThemeColor::rgb(0x42, 0x42, 0x42),                // THEMEDARK-340
        tooltip_dark_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),              // THEMEDARK-340
        tooltip_dark_text: ThemeColor::rgb(0xF1, 0xF1, 0xF1),                // THEMEDARK-340
        column_heading_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),              // THEMEDARK-215
        column_heading_line: ThemeColor::rgb(0x3D, 0x3D, 0x3D),              // THEMEDARK-215
        list_guide: ThemeColor::rgb(0x66, 0x66, 0x66),                       // THEMEDARK-337
        find_results_progress_rest: ThemeColor::rgb(0x70, 0x70, 0x70),       // FINDFILES-031
        toolbar_box_fill: ThemeColor::rgb(0x38, 0x38, 0x38),                 // THEMEDARK-042
        toolbar_box_hover_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),           // THEMEDARK-200
        toolbar_box_border: ThemeColor::rgb(0x42, 0x42, 0x42),               // THEMEDARK-042
        toolbar_box_empty_fill: ThemeColor::rgb(0x33, 0x33, 0x33),           // THEMEDARK-042
        toolbar_box_empty_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),         // THEMEDARK-042
        toolbar_box_open_border: ThemeColor::rgb(0x70, 0x70, 0x70),          // THEMEDARK-201
        grid_fill: ThemeColor::rgb(0x24, 0x24, 0x24),                        // THEMEDARK-204
        grid_border: ThemeColor::rgb(0x6A, 0x6A, 0x75),                      // THEMEDARK-204
        grid_line: ThemeColor::rgb(0x3D, 0x3D, 0x3D),                        // THEMEDARK-204
        grid_heading_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),                // THEMEDARK-204
        grid_heading_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),                // THEMEDARK-204
        grid_cell_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),                   // THEMEDARK-204
        dialog_check_box_disabled: ThemeColor::rgb(0x5C, 0x5C, 0x5C),        // THEMEDARK-206
        output_fill: ThemeColor::rgb(0x25, 0x25, 0x26),                      // THEMEDARK-210
        output_text: ThemeColor::rgb(0xF1, 0xF1, 0xF1),                      // THEMEDARK-210
        output_opened_line_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),          // THEMEDARK-212
        output_opened_line_border: ThemeColor::rgb(0x70, 0x70, 0x70),        // THEMEDARK-212
        output_build_message: ThemeColor::rgb(0x7E, 0xE0, 0x7E),             // THEMEDARK-220
        output_build_text: ThemeColor::rgb(0x99, 0x99, 0x99),                // THEMEDARK-220
        output_error: ThemeColor::rgb(0xF9, 0x73, 0x7B),                     // THEMEDARK-220
        output_warning: ThemeColor::rgb(0xFF, 0xDE, 0x91),                   // THEMEDARK-220
        output_information: ThemeColor::rgb(0x51, 0xB4, 0xFF),               // THEMEDARK-220
        output_first_custom: ThemeColor::rgb(0xFF, 0x8C, 0x00),              // THEMEDARK-220
        output_second_custom: ThemeColor::rgb(0xE9, 0x96, 0x7A),             // THEMEDARK-220
        output_third_custom: ThemeColor::rgb(0xC7, 0x7D, 0xDB),              // THEMEDARK-220
        output_fourth_custom: ThemeColor::rgb(0xB5, 0x83, 0x5A),             // THEMEDARK-220
        output_time_stamp: ThemeColor::rgb(0x64, 0x95, 0xED),                // THEMEDARK-221
        find_result_file_name: ThemeColor::rgb(0x99, 0x99, 0x99),            // THEMEDARK-222
        find_result_found_text: ThemeColor::rgb(0x7E, 0xE0, 0x7E),           // THEMEDARK-222
        git_box_border: ThemeColor::rgb(0x6A, 0x6A, 0x75),                   // THEMEDARK-160
        git_box_fill: ThemeColor::rgb(0x33, 0x33, 0x33),                     // THEMEDARK-160
        git_message_box_line: ThemeColor::rgb(0x6A, 0x6A, 0x75),             // THEMEDARK-160
        git_box_placeholder: ThemeColor::rgb(0x99, 0x99, 0x99),              // THEMEDARK-161
        git_box_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),                     // THEMEDARK-161
        git_button_fill: ThemeColor::rgb(0x3F, 0x3F, 0x46),                  // THEMEDARK-162
        git_button_border: ThemeColor::rgb(0x54, 0x54, 0x5C),                // THEMEDARK-162
        git_button_text: ThemeColor::rgb(0xF1, 0xF1, 0xF1),                  // THEMEDARK-162
        git_button_disabled_fill: ThemeColor::rgb(0x25, 0x25, 0x26),         // THEMEDARK-162
        git_button_disabled_border: ThemeColor::rgb(0x3F, 0x3F, 0x42),       // THEMEDARK-162
        git_branch_box_fill: ThemeColor::rgb(0x38, 0x38, 0x38),              // THEMEDARK-163
        git_branch_box_border: ThemeColor::rgb(0x42, 0x42, 0x42),            // THEMEDARK-163
        git_branch_box_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),              // THEMEDARK-163
        git_branch_box_open_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),         // THEMEDARK-163
        git_operation_glyph: ThemeColor::rgb(0xE2, 0xE2, 0xE2),              // THEMEDARK-164
        git_operation_glyph_highlighted: ThemeColor::rgb(0xE6, 0xE6, 0xE6),  // THEMEDARK-164
        git_operation_glyph_disabled: ThemeColor::rgb(0x4F, 0x4F, 0x4F),     // THEMEDARK-164
        git_section_name: ThemeColor::rgb(0xFA, 0xFA, 0xFA),                 // THEMEDARK-165
        git_commits_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),                 // THEMEDARK-165
        git_commits_link: ThemeColor::rgb(0xD6, 0xD6, 0xD6),                 // THEMEDARK-165
        git_empty_section_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),           // THEMEDARK-165
        git_tree_file_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),               // THEMEDARK-166
        git_tree_dim_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),                // THEMEDARK-166
        git_tree_row_hover_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),          // THEMEDARK-167
        git_header_button_hover_fill: ThemeColor::rgb(0x54, 0x54, 0x5C),     // THEMEDARK-168
        git_header_button_hover_border: ThemeColor::rgb(0x6A, 0x6A, 0x75),   // THEMEDARK-168
        git_header_button_hover_glyph: ThemeColor::rgb(0xE9, 0xE9, 0xE9),    // THEMEDARK-168
        git_amend_box_outline: ThemeColor::rgb(0xFA, 0xFA, 0xFA),            // THEMEDARK-169
        git_amend_label: ThemeColor::rgb(0xFA, 0xFA, 0xFA),                  // THEMEDARK-169
        git_section_hover_line: ThemeColor::rgb(0x83, 0xBE, 0xEB),           // THEMEDARK-170
        git_message_bar_fill: ThemeColor::rgb(0x43, 0x35, 0x19),             // THEMEDARK-184
        git_message_bar_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),             // THEMEDARK-184
        git_branch_picker_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),           // THEMEDARK-172
        git_branch_picker_border: ThemeColor::rgb(0x42, 0x42, 0x42),         // THEMEDARK-172
        git_branch_picker_list_line: ThemeColor::rgb(0x3D, 0x3D, 0x3D),      // THEMEDARK-172
        git_branch_picker_tab_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),       // THEMEDARK-172
        git_branch_picker_branch_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),    // THEMEDARK-172
        git_branch_picker_tab_hover_text: ThemeColor::rgb(0x99, 0x99, 0x99), // THEMEDARK-172
        git_branch_picker_tab_line: ThemeColor::rgb(0x99, 0x99, 0x99),       // THEMEDARK-172
        git_branch_picker_row_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),       // THEMEDARK-172
        git_branch_picker_row_border: ThemeColor::rgb(0x70, 0x70, 0x70),     // THEMEDARK-172
        git_branch_glyph: ThemeColor::rgb(0xE2, 0xE2, 0xE2),                 // THEMEDARK-173
        git_branch_glyph_dark: ThemeColor::rgb(0xB8, 0xB8, 0xB8),            // THEMEDARK-173
        git_branch_badge_remote: ThemeColor::rgb(0x51, 0xB4, 0xFF),          // THEMEDARK-173
        git_branch_badge_remote_menu: ThemeColor::rgb(0x5D, 0xB9, 0xFF),     // THEMEDARK-173
        git_branch_badge_following: ThemeColor::rgb(0x7E, 0xE0, 0x7E),       // THEMEDARK-173
        git_accent_on_menu: ThemeColor::rgb(0xEE, 0x38, 0x18),               // THEMEDARK-175
        git_accent_on_tool_window: ThemeColor::rgb(0xE3, 0x31, 0x11),        // THEMEDARK-175
        git_history_divider: ThemeColor::rgb(0x3D, 0x3D, 0x3D),              // THEMEDARK-176
        git_history_band: ThemeColor::rgb(0x38, 0x38, 0x38),                 // THEMEDARK-176
        git_history_heading_line: ThemeColor::rgb(0x38, 0x38, 0x38),         // THEMEDARK-176
        git_history_heading_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),         // THEMEDARK-176
        git_history_band_name: ThemeColor::rgb(0xFA, 0xFA, 0xFA),            // THEMEDARK-176
        git_history_tree_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),            // THEMEDARK-176
        git_history_tree_dim_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),        // THEMEDARK-176
        git_history_link_separator: ThemeColor::rgb(0xD6, 0xD6, 0xD6),       // THEMEDARK-177
        git_graph_first_line: ThemeColor::rgb(0x5C, 0xAA, 0xE5),             // THEMEDARK-178
        git_graph_selected: ThemeColor::rgb(0xFA, 0xFA, 0xFA),               // THEMEDARK-178
        git_graph_violet_line: ThemeColor::rgb(0xB1, 0x80, 0xD7),            // THEMEDARK-178, not captured
        git_graph_green_line: ThemeColor::rgb(0x6A, 0xAB, 0x73),             // THEMEDARK-178, not captured
        git_graph_orange_line: ThemeColor::rgb(0xD1, 0x86, 0x16),            // THEMEDARK-178, not captured
        git_label_text: ThemeColor::rgb(0x1F, 0x1F, 0x1F),                   // THEMEDARK-179
        git_label_muted_fill: ThemeColor::rgb(0x9A, 0x9A, 0x9A),             // GITHISTORY-033
        git_label_remote_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),            // GITHISTORY-033
        git_history_message_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),         // THEMEDARK-180
        git_history_meta_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),            // THEMEDARK-180
        git_history_outgoing_arrow: ThemeColor::rgb(0xE2, 0xE2, 0xE2),       // THEMEDARK-180
        git_history_selected_fill: ThemeColor::rgb(0x38, 0x38, 0x38),        // THEMEDARK-180
        git_history_toolbar_blue: ThemeColor::rgb(0x51, 0xB4, 0xFF),         // THEMEDARK-181
        git_history_toolbar_stroke: ThemeColor::rgb(0xE2, 0xE2, 0xE2),       // THEMEDARK-181
        git_history_toolbar_dim_stroke: ThemeColor::rgb(0xB2, 0xB2, 0xB2),   // THEMEDARK-181
        git_history_toolbar_disabled: ThemeColor::rgb(0x4E, 0x4E, 0x4E),     // THEMEDARK-181
        git_filter_history_fill: ThemeColor::rgb(0x38, 0x38, 0x38),          // THEMEDARK-183
        git_filter_history_border: ThemeColor::rgb(0x42, 0x42, 0x42),        // THEMEDARK-183
        git_filter_history_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),          // THEMEDARK-183
        navigation_bar_background: ThemeColor::rgb(0x42, 0x42, 0x42),        // THEMEDARK-062
        navigation_box_fill: ThemeColor::rgb(0x38, 0x38, 0x38),              // THEMEDARK-062
        navigation_box_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),              // THEMEDARK-062
        navigation_box_arrow: ThemeColor::rgb(0xD6, 0xD6, 0xD6),             // THEMEDARK-062
        navigation_box_open_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),         // THEMEDARK-335
        navigation_box_open_border: ThemeColor::rgb(0x70, 0x70, 0x70),       // THEMEDARK-335
        navigation_list_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),             // THEMEDARK-335
        navigation_list_border: ThemeColor::rgb(0x42, 0x42, 0x42),           // THEMEDARK-335
        navigation_list_text: ThemeColor::rgb(0xD6, 0xD6, 0xD6),             // THEMEDARK-335
        navigation_list_highlight_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),   // THEMEDARK-335
        navigation_list_highlight_border: ThemeColor::rgb(0x80, 0x80, 0x80), // THEMEDARK-335
        navigation_list_highlight_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),   // THEMEDARK-335
        navigation_scroll_arrow: ThemeColor::rgb(0x99, 0x99, 0x99),          // THEMEDARK-335, THEMEDARK-017
        embedded_editor_surface: ThemeColor::rgb(0x00, 0x1F, 0x33),          // THEMEDARK-400
        embedded_editor_frame: ThemeColor::rgb(0x00, 0x7A, 0xCC),            // THEMEDARK-401
        sticky_lines_border: ThemeColor::rgb(0x3D, 0x3D, 0x3D),              // THEMEDARK-560
        peek_tab_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),                    // THEMEDARK-402
        peek_tab_text: ThemeColor::rgb(0xFA, 0xFA, 0xFA),                    // THEMEDARK-402
        peek_dot: ThemeColor::rgb(0x66, 0x66, 0x66),                         // THEMEDARK-403
        peek_current_dot: ThemeColor::rgb(0x00, 0x7A, 0xCC),                 // THEMEDARK-403
        peek_definition_bar: ThemeColor::rgb(0x33, 0x99, 0xFF),              // THEMEDARK-404
        status_bar_debugging_fill: ThemeColor::rgb(0x86, 0x1B, 0x2D),        // THEMEDARK-308
        next_statement_fill: ThemeColor::rgb(0xC5, 0xC8, 0x70),              // THEMEDARK-312
        next_statement_elsewhere_fill: ThemeColor::rgb(0xAF, 0xA3, 0x80),    // THEMEDARK-723
        next_statement_text: ThemeColor::rgb(0x00, 0x00, 0x00),              // THEMEDARK-312
        other_call_fill: ThemeColor::rgb(0x4E, 0x4E, 0x4E),                  // THEMEDARK-312
        current_call_fill: ThemeColor::rgb(0x71, 0x92, 0x8E),                // THEMEDARK-720
        current_call_text: ThemeColor::rgb(0x00, 0x00, 0x00),                // THEMEDARK-720
        breakpoint_fill: ThemeColor::rgb(0x76, 0x2C, 0x2C),                  // THEMEDARK-309
        breakpoint_text: ThemeColor::rgb(0xFF, 0xFF, 0xFF),                  // THEMEDARK-309
        breakpoint_caret_fill: ThemeColor::rgb(0x7C, 0x3B, 0x3B),            // THEMEDARK-309
        breakpoint_caret_border: ThemeColor::rgb(0xC3, 0x51, 0x5C),          // THEMEDARK-611
        breakpoint_no_fill: ThemeColor::rgba(0x00, 0x00, 0x00, 0x00),        // THEMEDARK-309
        breakpoint_disabled_border: ThemeColor::rgb(0x8A, 0x8A, 0x8A),       // THEMEDARK-611
        breakpoint_scroll_bar: ThemeColor::rgb(0x9B, 0x3B, 0x45),            // THEMEDARK-611
        bookmark_scroll_bar: ThemeColor::rgb(0xC0, 0xC4, 0xC0),              // THEMEDARK-810
        breakpoint_box_focused_fill: ThemeColor::rgb(0x00, 0x1F, 0x33),      // THEMEDARK-310
        breakpoint_box_fill: ThemeColor::rgb(0x25, 0x25, 0x25),              // THEMEDARK-310
        line_note_text: ThemeColor::rgb(0x96, 0x96, 0x96),                   // THEMEDARK-620
        note_window_fill: ThemeColor::rgb(0x1F, 0x1F, 0x1F),                 // THEMEDARK-760
        note_window_border: ThemeColor::rgb(0x70, 0x70, 0x70),               // THEMEDARK-760
        list_faded_text: ThemeColor::rgb(0x7B, 0x7B, 0x7B),                  // THEMEDARK-420
        list_warning_text: ThemeColor::rgb(0xFF, 0xDE, 0x91),                // THEMEDARK-421
        changed_value_text: ThemeColor::rgb(0xF7, 0xA1, 0xA1),               // THEMEDARK-311
        tool_window_tab_frame: ThemeColor::rgb(0x99, 0x99, 0x99),            // THEMEDARK-501
        diagnostic_line: ThemeColor::rgb(0x55, 0x55, 0x55),                  // THEMEDARK-730
        diagnostic_ruler_mark: ThemeColor::rgb(0x47, 0x47, 0x47),            // THEMEDARK-730
        diagnostic_handle: ThemeColor::rgb(0xF1, 0xF1, 0xF1),                // THEMEDARK-731
        diagnostic_cover: ThemeColor::rgba(0xC7, 0xC7, 0xC7, 0x80),          // THEMEDARK-732
        diagnostic_grid: ThemeColor::rgb(0x33, 0x33, 0x37),                  // THEMEDARK-733
        diagnostic_grid_over_area: ThemeColor::rgb(0x5E, 0x82, 0x95),        // THEMEDARK-733
        diagnostic_area: ThemeColor::rgb(0x57, 0x7B, 0x8C),                  // THEMEDARK-734
        diagnostic_graph: ThemeColor::rgb(0x70, 0xA4, 0xBD),                 // THEMEDARK-734
        diagnostic_collection: ThemeColor::rgb(0xFC, 0xCB, 0x58),            // THEMEDARK-735
        diagnostic_bar: ThemeColor::rgb(0x71, 0x71, 0x71),                   // THEMEDARK-736
        diagnostic_break_all: ThemeColor::rgb(0x11, 0x7A, 0xD1),             // THEMEDARK-737
        diagnostic_step: ThemeColor::rgb(0xFC, 0xB7, 0x14),                  // THEMEDARK-737
        diagnostic_breakpoint: ThemeColor::rgb(0xBF, 0x3F, 0x00),            // THEMEDARK-737
        diagnostic_pointer_line: ThemeColor::rgb(0x70, 0x70, 0x70),          // THEMEDARK-738
        diagnostic_splitter: ThemeColor::rgb(0x42, 0x42, 0x42),              // THEMEDARK-739
        project_properties_search_fill: ThemeColor::rgb(0x3D, 0x3D, 0x3D),
        project_properties_chosen_section_fill: ThemeColor::rgb(0x66, 0x66, 0x66),
        project_properties_line: ThemeColor::rgb(0xDA, 0xDA, 0xDA),
        project_properties_box_fill: ThemeColor::rgb(0x38, 0x38, 0x38),
        project_properties_box_border: ThemeColor::rgb(0x42, 0x42, 0x42),
        project_properties_set_bar: ThemeColor::rgb(0x71, 0x60, 0xE8),
        project_properties_result_bar: ThemeColor::rgb(0xDA, 0xDA, 0xDA),
        project_properties_row_hover_fill: ThemeColor::rgb(0x26, 0x26, 0x26),
        packages_line: ThemeColor::rgb(0xB4, 0xB4, 0xB4),
        packages_row_fill: ThemeColor::rgb(0x66, 0x66, 0x66),
        packages_badge_fill: ThemeColor::rgb(0x00, 0x78, 0xD7),
        packages_badge_text: ThemeColor::rgb(0xFF, 0xFF, 0xFF),
        packages_code_fill: ThemeColor::rgb(0x2E, 0x2E, 0x2E),
        packages_cover: ThemeColor::rgba(0x1F, 0x1F, 0x1F, 0x99),
    }
}

/// Returns the Dark theme's sizes.
#[expect(clippy::too_many_lines, reason = "the function is one struct literal, a line per size the theme defines")]
const fn dark_metrics() -> ThemeMetrics {
    ThemeMetrics {
        menu_strip_height: LogicalPixels::new(34.0),
        menu_item_padding: LogicalPixels::new(10.0),
        menu_item_highlight_height: LogicalPixels::new(18.0),
        frame_margin: LogicalPixels::new(6.0),
        toolbar_row_height: LogicalPixels::new(24.0),
        toolbar_gap: LogicalPixels::new(13.0),
        splitter_width: LogicalPixels::new(6.0),
        smallest_pane_size: LogicalPixels::new(30.0),
        side_pane_width_fraction: 0.23,
        auto_hide_strip: LogicalPixels::new(31.0),
        pane_border_width: LogicalPixels::new(1.0),
        slid_out_splitter_width: LogicalPixels::new(3.0),
        slid_out_left_splitter_width: LogicalPixels::new(6.0),
        slid_out_smallest_size: LogicalPixels::new(27.0),
        slid_out_visible_behind: LogicalPixels::new(14.0),
        floating_panel_smallest_width: LogicalPixels::new(100.0),
        status_bar_height: LogicalPixels::new(24.0),
        status_bar_message_left: LogicalPixels::new(28.0),
        status_bar_message_gap: LogicalPixels::new(16.0),
        status_bar_message_smallest_width: LogicalPixels::new(160.0),
        status_bar_running_gap: LogicalPixels::new(88.0),
        status_bar_running_smallest_gap: LogicalPixels::new(8.0),
        status_bar_running_wide_window: LogicalPixels::new(1_200.0),
        status_bar_item_padding: LogicalPixels::new(12.0),
        status_bar_item_icon_gap: LogicalPixels::new(8.0),
        status_bar_triangle_width: LogicalPixels::new(8.0),
        status_bar_triangle_height: LogicalPixels::new(4.0),
        status_bar_triangle_gap: LogicalPixels::new(7.0),
        status_bar_progress_width: LogicalPixels::new(100.0),
        status_bar_progress_height: LogicalPixels::new(15.0),
        status_bar_warning_dot_size: LogicalPixels::new(6.0),
        tool_window_title_height: LogicalPixels::new(18.0),
        accent_line_height: LogicalPixels::new(2.0),
        tool_window_toolbar_height: LogicalPixels::new(31.0),
        tool_window_toolbar_inset: LogicalPixels::new(3.0),
        toolbar_button_width: LogicalPixels::new(22.0),
        search_box_height: LogicalPixels::new(21.0),
        search_box_inset: LogicalPixels::new(2.0),
        search_box_text_inset: LogicalPixels::new(5.0),
        search_box_caret_height: LogicalPixels::new(15.0),
        search_box_button_width: LogicalPixels::new(16.0),
        search_box_options_button_width: LogicalPixels::new(12.0),
        search_progress_height: LogicalPixels::new(2.0),
        search_progress_width_fraction: 0.15,
        search_option_list_end_gap: LogicalPixels::new(5.0),
        search_option_list_height: LogicalPixels::new(60.0),
        search_option_heading_height: LogicalPixels::new(23.0),
        search_option_heading_top: LogicalPixels::new(2.0),
        search_option_heading_inset: LogicalPixels::new(2.0),
        search_option_row_height: LogicalPixels::new(17.0),
        search_option_box_inset: LogicalPixels::new(4.0),
        search_option_label_gap: LogicalPixels::new(4.0),
        search_match_height: LogicalPixels::new(16.0),
        search_message_top: LogicalPixels::new(12.0),
        check_box_width: LogicalPixels::new(14.0),
        check_box_height: LogicalPixels::new(13.0),
        tree_row_height: LogicalPixels::new(19.0),
        tree_indent: LogicalPixels::new(18.0),
        tree_row_button_width: LogicalPixels::new(18.0),
        tree_row_letter_slot: LogicalPixels::new(20.0),
        tree_row_strikethrough: LogicalPixels::new(1.0),
        tree_status_slot_width: LogicalPixels::new(10.0),
        tree_status_glyph_size: LogicalPixels::new(8.0),
        icon_size: LogicalPixels::new(16.0),
        menu_row_height: LogicalPixels::new(22.0),
        menu_row_text_top: LogicalPixels::new(2.0),
        menu_icon_column: LogicalPixels::new(30.0),
        menu_shortcut_gap: LogicalPixels::new(38.0),
        menu_trailing_space: LogicalPixels::new(20.0),
        menu_separator_height: LogicalPixels::new(5.0),
        menu_vertical_padding: LogicalPixels::new(2.0),
        titled_menu_tab_height: LogicalPixels::new(22.0),
        titled_menu_tab_inset: LogicalPixels::new(12.0),
        titled_menu_least_width: LogicalPixels::new(358.0),
        titled_menu_icon_column: LogicalPixels::new(35.0),
        titled_menu_vertical_padding: LogicalPixels::new(5.0),
        titled_menu_side_gap: LogicalPixels::new(2.0),
        menu_shadow: LogicalPixels::new(4.0),
        tab_strip_height: LogicalPixels::new(20.0),
        tab_pull_distance: LogicalPixels::new(20.0),
        floating_window_top_border: LogicalPixels::new(3.0),
        tab_padding: LogicalPixels::new(5.0),
        dock_target_size: LogicalPixels::new(32.0),
        dock_target_gap: LogicalPixels::new(4.0),
        dock_plate_margin: LogicalPixels::new(4.0),
        dock_plate_corner_cut: LogicalPixels::new(6.0),
        dock_target_corner_radius: LogicalPixels::new(2.0),
        dock_glyph_inset: LogicalPixels::new(4.0),
        dock_glyph_line: LogicalPixels::new(1.0),
        dock_glyph_title_strip: LogicalPixels::new(3.0),
        dock_arrow_depth: LogicalPixels::new(4.0),
        dock_arrow_length: LogicalPixels::new(8.0),
        edge_target_inset: LogicalPixels::new(8.0),
        drop_preview_border: LogicalPixels::new(5.0),
        auto_hide_tab_bar: LogicalPixels::new(6.0),
        auto_hide_tab_gap: LogicalPixels::new(12.0),
        auto_hide_label_baseline: LogicalPixels::new(9.0),
        document_tab_height: LogicalPixels::new(22.0),
        document_tab_line: LogicalPixels::new(2.0),
        document_tab_gap: LogicalPixels::new(4.0),
        document_tab_label_inset: LogicalPixels::new(8.0),
        document_tab_stripe: LogicalPixels::new(4.0),
        document_tab_button_gap: LogicalPixels::new(2.0),
        document_tab_end_padding: LogicalPixels::new(5.0),
        document_tab_row_gap: LogicalPixels::new(1.0),
        tab_strip_pressed_button: LogicalPixels::new(14.0),
        tab_list_bar_width: LogicalPixels::new(8.0),
        tab_list_bar_height: LogicalPixels::new(2.0),
        tab_list_bar_top: LogicalPixels::new(1.0),
        document_tab_list_row_height: LogicalPixels::new(22.0),
        document_tab_list_inset: LogicalPixels::new(2.0),
        document_tab_list_glyph_gap: LogicalPixels::new(4.0),
        document_tab_list_name_left: LogicalPixels::new(39.0),
        document_tab_list_trailing_space: LogicalPixels::new(58.0),
        document_tab_list_cross_right: LogicalPixels::new(13.0),
        document_tab_list_shadow: LogicalPixels::new(3.0),
        editor_notes_margin: LogicalPixels::new(200.0),
        editor_notes_margin_gap: LogicalPixels::new(6.0),
        editor_indicator_margin: LogicalPixels::new(17.0),
        editor_inheritance_margin: LogicalPixels::new(18.0),
        editor_inheritance_border: LogicalPixels::new(1.0),
        editor_quick_action_distance: LogicalPixels::new(20.5),
        editor_quick_action_box_width: LogicalPixels::new(31.0),
        editor_quick_action_box_height: LogicalPixels::new(20.0),
        editor_quick_action_border: LogicalPixels::new(1.0),
        quick_action_menu_row_height: LogicalPixels::new(19.0),
        quick_action_menu_row_text_top: LogicalPixels::new(-1.0),
        quick_action_menu_separator_height: LogicalPixels::new(3.0),
        quick_action_menu_icon_column: LogicalPixels::new(1.0),
        quick_action_menu_label_gap: LogicalPixels::new(5.0),
        quick_action_arrow_size: LogicalPixels::new(20.0),
        quick_action_preview_least_width: LogicalPixels::new(410.0),
        quick_action_preview_inset: LogicalPixels::new(2.0),
        quick_action_preview_code_inset: LogicalPixels::new(3.0),
        quick_action_preview_code_left: LogicalPixels::new(22.0),
        quick_action_preview_heading_inset: LogicalPixels::new(4.0),
        quick_action_preview_heading_gap: LogicalPixels::new(6.0),
        quick_action_pointer_gap: LogicalPixels::new(8.0),
        quick_action_link_gap: LogicalPixels::new(10.0),
        editor_line_number_gap: LogicalPixels::new(37.0),
        editor_change_mark_width: LogicalPixels::new(5.0),
        editor_change_mark_border: LogicalPixels::new(1.0),
        editor_change_mark_stripe_period: LogicalPixels::new(7.0),
        editor_change_mark_stripe_thickness: LogicalPixels::new(1.0),
        editor_change_mark_triangle_width: LogicalPixels::new(8.0),
        editor_change_mark_triangle_height: LogicalPixels::new(10.0),
        editor_change_mark_scroll_width: LogicalPixels::new(6.0),
        editor_change_mark_scroll_min_height: LogicalPixels::new(3.0),
        comparison_sign_strip_width: LogicalPixels::new(8.0),
        comparison_sign_strip_gap: LogicalPixels::new(2.0),
        comparison_word_border_width: LogicalPixels::new(2.0),
        merge_toolbar_height: LogicalPixels::new(28.0),
        merge_counts_height: LogicalPixels::new(26.0),
        merge_counts_button_width: LogicalPixels::new(27.0),
        merge_heading_height: LogicalPixels::new(25.0),
        merge_heading_box: LogicalPixels::new(14.0),
        merge_block_box: LogicalPixels::new(12.0),
        merge_box_strip_width: LogicalPixels::new(20.0),
        merge_inset: LogicalPixels::new(6.0),
        merge_splitter_width: LogicalPixels::new(3.0),
        merge_conflict_bar_height: LogicalPixels::new(27.0),
        comparison_filler_line_width: LogicalPixels::new(1.0),
        comparison_filler_line_distance: LogicalPixels::new(10.0),
        // Together as high as measured (COMPARE-010).
        comparison_upper_line_height: LogicalPixels::new(28.0),
        comparison_scroll_mark_height: LogicalPixels::new(3.0),
        comparison_scroll_mark_border: LogicalPixels::new(2.0),
        comparison_overview_width: LogicalPixels::new(68.0),
        comparison_overview_column_width: LogicalPixels::new(16.0),
        comparison_overview_column_gap: LogicalPixels::new(12.0),
        comparison_overview_column_inset: LogicalPixels::new(10.0),
        comparison_overview_mark_height: LogicalPixels::new(3.0),
        comparison_overview_frame_thickness: LogicalPixels::new(2.0),
        comparison_overview_frame_room: LogicalPixels::new(5.0),
        comparison_overview_frame_room_above: LogicalPixels::new(1.0),
        comparison_overview_frame_radius: LogicalPixels::new(3.0),
        comparison_overview_frame_height: LogicalPixels::new(8.0),
        comparison_line_count_height: LogicalPixels::new(20.0),
        comparison_line_count_inset: LogicalPixels::new(6.0),
        comparison_least_width_with_line_counts: LogicalPixels::new(440.0),
        comparison_least_width_with_hidden_count: LogicalPixels::new(520.0),
        comparison_least_width_with_summary_text: LogicalPixels::new(560.0),
        comparison_least_width_with_staging_texts: LogicalPixels::new(820.0),
        comparison_names_height: LogicalPixels::new(28.0),
        comparison_names_inset: LogicalPixels::new(8.0),
        comparison_name_icon_gap: LogicalPixels::new(4.0),
        comparison_smallest_side_width: LogicalPixels::new(100.0),
        editor_outlining_margin: LogicalPixels::new(16.0),
        editor_text_inset: LogicalPixels::new(4.0),
        editor_bottom_bar_height: LogicalPixels::new(19.0),
        editor_bottom_bar_gap: LogicalPixels::new(8.0),
        editor_bottom_bar_item_padding: LogicalPixels::new(4.0),
        zoom_box_width: LogicalPixels::new(60.0),
        editor_guide_dash: LogicalPixels::new(4.0),
        editor_guide_gap: LogicalPixels::new(2.0),
        editor_space_dot: LogicalPixels::new(2.0),
        editor_tab_arrow_head: LogicalPixels::new(3.0),
        editor_caret_width: LogicalPixels::new(1.0),
        editor_diagnostic_line_thickness: LogicalPixels::new(1.0),
        editor_caret_line_border: LogicalPixels::new(2.0),
        editor_line_height: LogicalPixels::new(17.0),
        editor_reference_hint_height: LogicalPixels::new(12.75),
        reference_list_width: LogicalPixels::new(700.0), // REFHINT-053
        reference_list_row_height: LogicalPixels::new(19.0),
        reference_list_padding: LogicalPixels::new(8.0),
        reference_list_footer_height: LogicalPixels::new(26.0),
        reference_list_offset: LogicalPixels::new(18.0),
        reference_hint_glyph_size: LogicalPixels::new(9.0),
        reference_list_pointer_height: LogicalPixels::new(11.0),
        editor_line_note_gap: LogicalPixels::new(18.0),            // THEMEDARK-620
        mark_note_gap: LogicalPixels::new(14.0),                   // THEMEDARK-761
        mark_note_tip_height: LogicalPixels::new(12.0),            // THEMEDARK-761
        mark_note_window_offset: LogicalPixels::new(11.0),         // THEMEDARK-761
        exception_window_width: LogicalPixels::new(414.0),         // THEMEDARK-760
        exception_window_minimum_width: LogicalPixels::new(240.0), // THEMEDARK-760
        exception_window_minimum_height: LogicalPixels::new(80.0), // THEMEDARK-760
        exception_window_inset: LogicalPixels::new(9.0),           // THEMEDARK-760
        exception_window_text_height: LogicalPixels::new(160.0),   // THEMEDARK-762
        exception_window_corner: LogicalPixels::new(12.0),         // THEMEDARK-762
        exception_window_check_box: LogicalPixels::new(12.0),      // THEMEDARK-762
        editor_line_number_leading: LogicalPixels::new(27.0),
        editor_scroll_bar_width: LogicalPixels::new(20.0),
        editor_scroll_thumb_width: LogicalPixels::new(11.0),
        scroll_arrow_length: LogicalPixels::new(5.0),
        scroll_arrow_breadth: LogicalPixels::new(9.0),
        scroll_arrow_inset: LogicalPixels::new(6.0),
        scroll_arrow_row_step: LogicalPixels::new(19.0),  // SCROLLBAR-010
        scroll_arrow_side_step: LogicalPixels::new(12.0), // SCROLLBAR-010
        editor_horizontal_thumb_height: LogicalPixels::new(9.0),
        editor_horizontal_scroll_bar_room: LogicalPixels::new(120.0),
        editor_scroll_caret_mark: LogicalPixels::new(2.0),
        editor_scroll_mark_left: LogicalPixels::new(12.0),
        editor_scroll_mark_width: LogicalPixels::new(5.0),
        editor_scroll_mark_height: LogicalPixels::new(6.0),
        editor_line_bar_width: LogicalPixels::new(4.0),
        editor_line_bar_scroll_mark_width: LogicalPixels::new(5.0),
        editor_line_bar_scroll_mark_height: LogicalPixels::new(3.0),
        inheritance_menu_max_height: LogicalPixels::new(400.0),
        inheritance_menu_padding: LogicalPixels::new(2.0),
        inheritance_menu_heading_icon_left: LogicalPixels::new(7.0),
        inheritance_menu_heading_text_left: LogicalPixels::new(31.0),
        inheritance_menu_target_icon_left: LogicalPixels::new(22.0),
        inheritance_menu_target_text_left: LogicalPixels::new(46.0),
        inheritance_menu_scroll_column: LogicalPixels::new(18.0),
        inheritance_menu_scroll_width: LogicalPixels::new(9.0),
        inheritance_menu_scroll_inset: LogicalPixels::new(5.0),
        inheritance_menu_scroll_arrow_width: LogicalPixels::new(7.0),
        inheritance_menu_scroll_arrow_height: LogicalPixels::new(4.0),
        inheritance_menu_trailing_space: LogicalPixels::new(12.0),
        completion_row_height: LogicalPixels::new(20.0),
        completion_rows_max_height: LogicalPixels::new(171.0),
        completion_border_width: LogicalPixels::new(1.0),
        completion_icon_column_width: LogicalPixels::new(19.0),
        completion_icon_size: LogicalPixels::new(16.0),
        completion_text_inset: LogicalPixels::new(2.0),
        completion_gap_below_line: LogicalPixels::new(4.0),
        completion_scroll_bar_width: LogicalPixels::new(18.0),
        completion_scroll_thumb_width: LogicalPixels::new(9.0),
        completion_filter_bar_height: LogicalPixels::new(28.0),
        completion_filter_button_size: LogicalPixels::new(24.0),
        completion_filter_button_pitch: LogicalPixels::new(28.0),
        completion_expander_separator_width: LogicalPixels::new(2.0),
        completion_typed_text_line_width: LogicalPixels::new(2.0),
        completion_description_padding_left: LogicalPixels::new(3.0),
        completion_description_padding_top: LogicalPixels::new(3.0),
        completion_description_padding_right: LogicalPixels::new(4.0),
        completion_description_line_height: LogicalPixels::new(16.0),
        symbol_information_text_inset: LogicalPixels::new(12.0),
        symbol_information_line_inset: LogicalPixels::new(7.5),
        symbol_information_line_height: LogicalPixels::new(15.0),
        symbol_information_section_gap: LogicalPixels::new(8.0),
        symbol_information_maximum_width: LogicalPixels::new(1_250.0),
        symbol_information_line_gap: LogicalPixels::new(1.0),
        parameter_info_line_gap: LogicalPixels::new(5.0),
        parameter_info_line_height: LogicalPixels::new(16.0),
        parameter_info_text_inset: LogicalPixels::new(4.0),
        parameter_info_arrow_size: LogicalPixels::new(12.0),
        parameter_info_arrow_gap: LogicalPixels::new(4.0),
        rename_box_border_width: LogicalPixels::new(1.0),
        rename_box_inset: LogicalPixels::new(5.0),
        rename_box_bottom_inset: LogicalPixels::new(3.0),
        rename_box_field_height: LogicalPixels::new(18.0),
        rename_box_field_minimum_width: LogicalPixels::new(168.0),
        rename_box_field_text_inset: LogicalPixels::new(2.0),
        rename_box_row_height: LogicalPixels::new(16.0),
        rename_box_row_gap: LogicalPixels::new(3.0),
        rename_box_keys_gap: LogicalPixels::new(7.0),
        rename_box_arrow_width: LogicalPixels::new(20.0),
        rename_box_check_box_size: LogicalPixels::new(14.0),
        rename_box_check_box_label_gap: LogicalPixels::new(6.0),
        rename_box_check_row_height: LogicalPixels::new(20.0),
        rename_box_check_rows_gap: LogicalPixels::new(6.0),
        rename_box_check_rows_keys_gap: LogicalPixels::new(2.0),
        rename_box_mark_size: LogicalPixels::new(12.0),
        rename_box_mark_gap: LogicalPixels::new(4.0),
        rename_box_line_gap: LogicalPixels::new(1.0),
        question_minimum_width: LogicalPixels::new(336.0),
        question_maximum_width: LogicalPixels::new(560.0),
        question_heading_size: LogicalPixels::new(15.0),
        question_wide_button_width: LogicalPixels::new(86.0),
        question_wide_button_gap: LogicalPixels::new(6.0),
        packages_preview_width: LogicalPixels::new(484.0),
        packages_preview_height: LogicalPixels::new(491.0),
        packages_licenses_width: LogicalPixels::new(436.0),
        packages_licenses_height: LogicalPixels::new(443.0),
        recovery_dialog_width: LogicalPixels::new(700.0),
        recovery_name_width: LogicalPixels::new(180.0),
        recovery_folder_minimum_width: LogicalPixels::new(160.0),
        recovery_time_width: LogicalPixels::new(116.0),
        recovery_remark_width: LogicalPixels::new(150.0),
        dialog_title_bar_height: LogicalPixels::new(30.0),
        dialog_title_inset: LogicalPixels::new(8.0),
        dialog_content_inset: LogicalPixels::new(21.0),
        dialog_question_top: LogicalPixels::new(20.0),
        dialog_question_line_height: LogicalPixels::new(16.0),
        dialog_list_gap: LogicalPixels::new(6.0),
        question_list_height: LogicalPixels::new(157.0),
        comparison_sign_width: LogicalPixels::new(16.0),
        question_detail_gap: LogicalPixels::new(12.0),
        dialog_list_text_inset: LogicalPixels::new(7.0),
        dialog_button_top: LogicalPixels::new(19.0),
        dialog_button_width: LogicalPixels::new(80.0),
        dialog_button_padding: LogicalPixels::new(10.0),
        dialog_button_height: LogicalPixels::new(24.0),
        dialog_button_gap: LogicalPixels::new(10.0),
        dialog_button_bottom: LogicalPixels::new(20.0),
        dialog_text_box_height: LogicalPixels::new(24.0),
        dialog_text_box_text_inset: LogicalPixels::new(5.0),
        tree_name_field_height: LogicalPixels::new(17.0),
        tree_name_field_text_inset: LogicalPixels::new(3.0),
        tree_name_field_room: LogicalPixels::new(6.0),
        go_to_line_dialog_width: LogicalPixels::new(300.0),
        new_item_dialog_width: LogicalPixels::new(460.0),
        previewed_changes_width: LogicalPixels::new(544.0),
        previewed_changes_height: LogicalPixels::new(404.0),
        previewed_changes_minimum_width: LogicalPixels::new(320.0),
        previewed_changes_minimum_height: LogicalPixels::new(300.0),
        previewed_changes_inset: LogicalPixels::new(10.0),
        previewed_changes_tree_height: LogicalPixels::new(105.0),
        previewed_changes_button_width: LogicalPixels::new(86.0),
        previewed_changes_button_height: LogicalPixels::new(24.0),
        previewed_changes_button_gap: LogicalPixels::new(7.0),
        // specs/solution-explorer/references.md, Measurements: the page without the list of other pages. The smallest size is our own.
        startup_page_width: LogicalPixels::new(992.0),
        startup_page_height: LogicalPixels::new(543.0),
        startup_page_minimum_width: LogicalPixels::new(560.0),
        startup_page_minimum_height: LogicalPixels::new(360.0),
        startup_page_list_width: LogicalPixels::new(192.0),
        startup_page_profile_height: LogicalPixels::new(30.0),
        startup_page_row_height: LogicalPixels::new(24.0),
        startup_page_button_size: LogicalPixels::new(24.0),
        startup_page_indent: LogicalPixels::new(19.0),
        project_properties_search_height: LogicalPixels::new(36.0),
        project_properties_margin: LogicalPixels::new(9.0),
        project_properties_navigation_width: LogicalPixels::new(184.0),
        project_properties_category_height: LogicalPixels::new(28.0),
        project_properties_section_height: LogicalPixels::new(21.0),
        project_properties_section_indent: LogicalPixels::new(8.0),
        project_properties_heading_height: LogicalPixels::new(40.0),
        project_properties_rows_start: LogicalPixels::new(128.0),
        project_properties_row_height: LogicalPixels::new(80.0),
        project_properties_box_width: LogicalPixels::new(300.0),
        project_properties_text_box_height: LogicalPixels::new(23.0),
        project_properties_several_lines_height: LogicalPixels::new(64.0),
        project_properties_list_height: LogicalPixels::new(21.0),
        project_properties_description_width: LogicalPixels::new(500.0),
        project_properties_set_bar_width: LogicalPixels::new(2.0),
        project_properties_result_bar_width: LogicalPixels::new(3.0),
        project_properties_result_height: LogicalPixels::new(23.0),
        project_properties_box_indent: LogicalPixels::new(4.0),
        project_properties_gap: LogicalPixels::new(8.0),
        project_properties_line_gap: LogicalPixels::new(4.0),
        project_properties_gear_size: LogicalPixels::new(16.0),
        project_properties_new_using_width: LogicalPixels::new(200.0),
        project_properties_using_width: LogicalPixels::new(275.0),
        project_properties_using_alias_width: LogicalPixels::new(188.0),
        project_properties_using_gap: LogicalPixels::new(25.0),
        project_properties_using_row_height: LogicalPixels::new(30.0),
        reference_dialog_width: LogicalPixels::new(784.0),
        reference_dialog_height: LogicalPixels::new(542.0),
        reference_dialog_minimum_width: LogicalPixels::new(480.0),
        reference_dialog_minimum_height: LogicalPixels::new(240.0),
        reference_dialog_side_width: LogicalPixels::new(190.0),
        reference_dialog_gap: LogicalPixels::new(6.0),
        reference_dialog_button_width: LogicalPixels::new(75.0),
        reference_dialog_button_height: LogicalPixels::new(23.0),
        reference_name_width: LogicalPixels::new(150.0),
        reference_row_height: LogicalPixels::new(16.0),
        // specs/shell/new-project.md, Measurements. The smallest size is our own.
        go_to_all_width: LogicalPixels::new(790.0),
        go_to_all_height: LogicalPixels::new(495.0),
        go_to_all_smallest_width: LogicalPixels::new(420.0),
        go_to_all_smallest_height: LogicalPixels::new(240.0),
        go_to_all_inset: LogicalPixels::new(7.0),
        go_to_all_field_height: LogicalPixels::new(22.0),
        go_to_all_filter_row_height: LogicalPixels::new(31.0),
        go_to_all_filter_height: LogicalPixels::new(22.0),
        go_to_all_row_height: LogicalPixels::new(42.0),
        go_to_all_preview_height: LogicalPixels::new(230.0),
        go_to_all_preview_heading_height: LogicalPixels::new(25.0),
        wide_dialog_title_button_width: LogicalPixels::new(40.0),
        project_dialog_width: LogicalPixels::new(1464.0),
        project_dialog_height: LogicalPixels::new(818.0),
        project_dialog_minimum_width: LogicalPixels::new(900.0),
        project_dialog_minimum_height: LogicalPixels::new(560.0),
        project_dialog_margin: LogicalPixels::new(24.0),
        project_dialog_heading_height: LogicalPixels::new(34.0),
        project_dialog_side_width: LogicalPixels::new(493.0),
        project_dialog_search_width: LogicalPixels::new(357.0),
        project_dialog_search_top: LogicalPixels::new(14.0),
        project_dialog_filter_width: LogicalPixels::new(166.0),
        project_dialog_filter_gap: LogicalPixels::new(21.0),
        project_dialog_button_width: LogicalPixels::new(90.0),
        project_dialog_button_height: LogicalPixels::new(28.0),
        project_dialog_button_gap: LogicalPixels::new(6.0),
        project_dialog_subheading_height: LogicalPixels::new(24.0),
        project_dialog_box_width: LogicalPixels::new(552.0),
        project_dialog_label_gap: LogicalPixels::new(9.0),
        project_dialog_box_gap: LogicalPixels::new(12.0),
        project_dialog_browse_width: LogicalPixels::new(35.0),
        project_dialog_browse_gap: LogicalPixels::new(16.0),
        project_kind_picture_size: LogicalPixels::new(28.0),
        project_kind_row_height: LogicalPixels::new(79.0),
        project_kind_tall_row_height: LogicalPixels::new(94.0),
        project_used_kind_row_height: LogicalPixels::new(32.0),
        project_kind_picture_left: LogicalPixels::new(15.0),
        project_kind_text_left: LogicalPixels::new(52.0),
        project_kind_row_inset: LogicalPixels::new(7.0),
        project_kind_line_height: LogicalPixels::new(18.0),
        project_kind_label_height: LogicalPixels::new(17.0),
        project_kind_label_gap: LogicalPixels::new(10.0),
        project_kind_label_padding: LogicalPixels::new(7.0),
        project_kind_label_rounding: LogicalPixels::new(3.0),
        identity_dialog_width: LogicalPixels::new(400.0),
        push_failed_dialog_width: LogicalPixels::new(425.0),
        push_failed_dialog_height: LogicalPixels::new(153.0),
        git_operation_button_width: LogicalPixels::new(75.0),
        git_operation_button_height: LogicalPixels::new(23.0),
        dialog_radio_size: LogicalPixels::new(13.0),
        new_item_name_minimum_width: LogicalPixels::new(240.0),
        new_item_folder_gap: LogicalPixels::new(4.0),
        dialog_resize_edge: LogicalPixels::new(4.0),
        undo_list_width: LogicalPixels::new(240.0),
        undo_list_text_left: LogicalPixels::new(8.0),
        undo_list_count_line_height: LogicalPixels::new(24.0),
        toolbar_drop_down_width: LogicalPixels::new(10.0),
        toolbar_grip_gap: LogicalPixels::new(3.0),
        toolbar_group_gap: LogicalPixels::new(4.0),
        breakpoint_bar_width: LogicalPixels::new(220.0),
        breakpoint_bar_height: LogicalPixels::new(22.0),
        breakpoint_bar_line_height: LogicalPixels::new(20.0),
        tooltip_gap: LogicalPixels::new(4.0),
        tooltip_height: LogicalPixels::new(25.0),
        tooltip_line_height: LogicalPixels::new(20.0),
        tooltip_text_inset: LogicalPixels::new(7.0),
        tooltip_wrap_width: LogicalPixels::new(600.0),
        list_row_height: LogicalPixels::new(20.0),
        column_heading_height: LogicalPixels::new(20.0),
        list_cell_inset: LogicalPixels::new(4.0),
        column_minimum_width: LogicalPixels::new(35.0),
        column_line_reach: LogicalPixels::new(2.0),
        column_landing_mark_width: LogicalPixels::new(2.0),
        column_sort_mark_width: LogicalPixels::new(7.0),
        column_sort_mark_height: LogicalPixels::new(4.0),
        list_level_indent: LogicalPixels::new(10.0),
        list_group_indent: LogicalPixels::new(62.0),
        list_expander_left: LogicalPixels::new(6.0),
        list_guide_left: LogicalPixels::new(49.0),
        list_guide_width: LogicalPixels::new(4.0),
        list_nested_expander_left: LogicalPixels::new(7.0),
        list_nested_columns_left: LogicalPixels::new(25.0),
        list_fold_slot_width: LogicalPixels::new(14.0),
        list_leading_icon_gap: LogicalPixels::new(5.0),
        test_explorer_duration_width: LogicalPixels::new(75.0),
        test_explorer_traits_width: LogicalPixels::new(50.0),
        test_explorer_message_width: LogicalPixels::new(117.0),
        test_explorer_search_box_width: LogicalPixels::new(246.0),
        test_explorer_status_height: LogicalPixels::new(24.0),
        test_explorer_details_border: LogicalPixels::new(3.0),
        test_explorer_list_fraction: 0.52,
        test_explorer_narrow_width: LogicalPixels::new(700.0),
        test_explorer_details_inset: LogicalPixels::new(8.0),
        value_filter_gap: LogicalPixels::new(6.0),
        value_filter_inset: LogicalPixels::new(6.0),
        value_filter_rows: 16,
        list_message_top: LogicalPixels::new(6.0),
        toolbar_text_button_start: LogicalPixels::new(4.0),
        toolbar_text_button_gap: LogicalPixels::new(4.0),
        toolbar_text_button_end: LogicalPixels::new(6.0),
        toolbar_box_height: LogicalPixels::new(22.0),
        toolbar_box_border: LogicalPixels::new(1.0),
        toolbar_box_text_inset: LogicalPixels::new(5.0),
        configuration_box_width: LogicalPixels::new(65.0),
        platform_box_width: LogicalPixels::new(110.0),
        debug_toolbar_box_gap: LogicalPixels::new(6.0),
        toolbar_list_row_height: LogicalPixels::new(19.0),
        toolbar_list_text_inset: LogicalPixels::new(8.0),
        toolbar_list_trailing_space: LogicalPixels::new(8.0),
        startup_item_label_maximum_width: LogicalPixels::new(200.0),
        configuration_manager_width: LogicalPixels::new(700.0),
        configuration_manager_height: LogicalPixels::new(441.0),
        configuration_dialog_inset: LogicalPixels::new(12.0),
        configuration_dialog_gap: LogicalPixels::new(6.0),
        configuration_manager_box_width: LogicalPixels::new(334.0),
        configuration_grid_heading_height: LogicalPixels::new(24.0),
        configuration_grid_row_height: LogicalPixels::new(25.0),
        configuration_grid_project_width: LogicalPixels::new(197.0),
        configuration_grid_configuration_width: LogicalPixels::new(132.0),
        configuration_grid_platform_width: LogicalPixels::new(131.0),
        configuration_grid_build_width: LogicalPixels::new(98.0),
        configuration_grid_deploy_width: LogicalPixels::new(99.0),
        configuration_grid_check_box_size: LogicalPixels::new(13.0),
        configuration_grid_box_height: LogicalPixels::new(23.0),
        configuration_dialog_label_gap: LogicalPixels::new(3.0),
        configuration_dialog_inner_gap: LogicalPixels::new(2.0),
        configuration_dialog_arrow_inset: LogicalPixels::new(4.0),
        configuration_grid_check_cell_padding: LogicalPixels::new(3.0),
        new_configuration_dialog_width: LogicalPixels::new(422.0),
        new_configuration_dialog_height: LogicalPixels::new(225.0),
        new_platform_dialog_width: LogicalPixels::new(335.0),
        new_platform_dialog_height: LogicalPixels::new(221.0),
        new_configuration_box_width: LogicalPixels::new(396.0),
        new_platform_box_width: LogicalPixels::new(308.0),
        edit_configurations_dialog_width: LogicalPixels::new(415.0),
        edit_configurations_dialog_height: LogicalPixels::new(345.0),
        edit_configurations_list_width: LogicalPixels::new(278.0),
        edit_configurations_list_height: LogicalPixels::new(203.0),
        edit_configurations_row_height: LogicalPixels::new(19.0),
        edit_configurations_button_width: LogicalPixels::new(103.0),
        edit_configurations_button_gap: LogicalPixels::new(12.0),
        configuration_dialog_button_width: LogicalPixels::new(86.0),
        configuration_dialog_button_gap: LogicalPixels::new(9.0),
        toolbar_search_box_minimum_width: LogicalPixels::new(80.0),
        error_list_box_width: LogicalPixels::new(150.0),
        error_list_search_box_width: LogicalPixels::new(200.0),
        error_list_severity_width: LogicalPixels::new(38.0),
        error_list_code_width: LogicalPixels::new(70.0),
        error_list_project_width: LogicalPixels::new(140.0),
        error_list_file_width: LogicalPixels::new(140.0),
        error_list_line_width: LogicalPixels::new(50.0),
        error_list_path_width: LogicalPixels::new(300.0),
        error_list_column_width: LogicalPixels::new(60.0),
        error_list_source_width: LogicalPixels::new(100.0),
        share_bar_width: LogicalPixels::new(150.0), // THEMEDARK-262, as the ones below
        share_bar_height: LogicalPixels::new(13.0),
        coverage_row_height: LogicalPixels::new(27.0),
        coverage_number_width: LogicalPixels::new(80.0),
        coverage_share_width: LogicalPixels::new(220.0),
        coverage_name_minimum_width: LogicalPixels::new(120.0),
        coverage_grouping_box_width: LogicalPixels::new(190.0),
        coverage_filter_box_width: LogicalPixels::new(200.0),
        coverage_measure_width: LogicalPixels::new(160.0),
        coverage_class_width: LogicalPixels::new(300.0),
        coverage_summary_name_width: LogicalPixels::new(160.0),
        task_list_scope_box_width: LogicalPixels::new(150.0),
        task_list_search_box_width: LogicalPixels::new(200.0),
        task_list_priority_width: LogicalPixels::new(38.0),
        task_list_project_width: LogicalPixels::new(150.0),
        task_list_file_width: LogicalPixels::new(150.0),
        task_list_line_width: LogicalPixels::new(50.0),
        task_list_path_width: LogicalPixels::new(300.0),
        task_list_column_width: LogicalPixels::new(60.0),
        exception_settings_break_width: LogicalPixels::new(933.0),
        exception_settings_conditions_width: LogicalPixels::new(466.0),
        exception_settings_actions_width: LogicalPixels::new(260.0),
        exception_settings_search_box_width: LogicalPixels::new(776.0),
        exception_settings_name_box_width: LogicalPixels::new(400.0),
        bookmarks_name_width: LogicalPixels::new(260.0),
        bookmarks_file_width: LogicalPixels::new(420.0),
        bookmarks_line_width: LogicalPixels::new(82.0),
        breakpoints_name_width: LogicalPixels::new(218.0),
        breakpoints_labels_width: LogicalPixels::new(204.0),
        breakpoints_condition_width: LogicalPixels::new(237.0),
        breakpoints_hit_count_width: LogicalPixels::new(79.0),
        breakpoints_file_width: LogicalPixels::new(300.0),
        breakpoints_search_box_width: LogicalPixels::new(296.0),
        breakpoints_dialog_width: LogicalPixels::new(790.0),
        breakpoint_labels_dialog_width: LogicalPixels::new(312.0),
        breakpoint_labels_inset: LogicalPixels::new(12.0),
        breakpoint_labels_list_height: LogicalPixels::new(131.0),
        breakpoint_labels_add_width: LogicalPixels::new(68.0),
        call_stack_mark_width: LogicalPixels::new(17.0),
        call_stack_language_width: LogicalPixels::new(120.0),
        call_stack_search_box_width: LogicalPixels::new(222.0),
        session_box_width: LogicalPixels::new(200.0),
        stack_frame_box_width: LogicalPixels::new(240.0),
        processes_mark_width: LogicalPixels::new(20.0),
        processes_name_width: LogicalPixels::new(160.0),
        processes_id_width: LogicalPixels::new(56.0),
        processes_state_width: LogicalPixels::new(75.0),
        processes_kind_width: LogicalPixels::new(90.0),
        breakpoint_box_top: LogicalPixels::new(15.0),
        breakpoint_box_bottom: LogicalPixels::new(21.0),
        breakpoint_box_row_height: LogicalPixels::new(22.0),
        breakpoint_box_add_row_height: LogicalPixels::new(24.0),
        breakpoint_box_check_row_height: LogicalPixels::new(26.0),
        breakpoint_box_actions_top: LogicalPixels::new(5.0),
        breakpoint_box_button_top: LogicalPixels::new(10.0),
        breakpoint_box_inset: LogicalPixels::new(19.0),
        breakpoint_box_list_inset: LogicalPixels::new(69.0),
        breakpoint_box_kind_width: LogicalPixels::new(176.0),
        breakpoint_box_comparison_width: LogicalPixels::new(126.0),
        breakpoint_box_text_width: LogicalPixels::new(503.0),
        breakpoint_box_awaited_width: LogicalPixels::new(301.0),
        breakpoint_box_gap: LogicalPixels::new(5.0),
        breakpoint_box_awaited_gap: LogicalPixels::new(14.0),
        breakpoint_box_button_width: LogicalPixels::new(75.0),
        breakpoint_box_button_height: LogicalPixels::new(23.0),
        variables_name_width: LogicalPixels::new(618.0),
        variables_value_width: LogicalPixels::new(930.0),
        quick_watch_width: LogicalPixels::new(988.0),
        quick_watch_height: LogicalPixels::new(595.0),
        quick_watch_minimum_width: LogicalPixels::new(560.0),
        quick_watch_minimum_height: LogicalPixels::new(320.0),
        quick_watch_inset: LogicalPixels::new(23.0),
        quick_watch_button_width: LogicalPixels::new(100.0),
        quick_watch_button_height: LogicalPixels::new(26.0),
        quick_watch_button_gap: LogicalPixels::new(10.0),
        quick_watch_box_gap: LogicalPixels::new(20.0),
        quick_watch_name_width: LogicalPixels::new(313.0),
        quick_watch_value_width: LogicalPixels::new(457.0),
        variables_search_box_width: LogicalPixels::new(222.0),
        variables_depth_box_width: LogicalPixels::new(40.0),
        list_check_box_size: LogicalPixels::new(12.0),
        list_check_box_gap: LogicalPixels::new(4.0),
        immediate_line_height: LogicalPixels::new(15.0),
        immediate_text_inset: LogicalPixels::new(3.0),
        output_text_inset: LogicalPixels::new(13.0),
        output_source_box_width: LogicalPixels::new(230.0),
        output_source_box_minimum_width: LogicalPixels::new(80.0),
        options_window_width: LogicalPixels::new(900.0),
        options_window_height: LogicalPixels::new(600.0),
        options_window_minimum_width: LogicalPixels::new(640.0),
        options_window_minimum_height: LogicalPixels::new(420.0),
        options_window_edge: LogicalPixels::new(12.0),
        options_search_top: LogicalPixels::new(8.0),
        options_tree_top: LogicalPixels::new(5.0),
        options_tree_width: LogicalPixels::new(242.0),
        options_tree_row_height: LogicalPixels::new(18.0),
        options_tree_indent: LogicalPixels::new(19.0),
        options_tree_name_gap: LogicalPixels::new(7.0),
        options_page_start: LogicalPixels::new(19.0),
        options_buttons_top: LogicalPixels::new(21.0),
        options_button_width: LogicalPixels::new(86.0),
        options_button_gap: LogicalPixels::new(9.0),
        options_row_height: LogicalPixels::new(19.0),
        options_item_gap: LogicalPixels::new(6.0),
        options_check_box_size: LogicalPixels::new(13.0),
        options_check_box_label_gap: LogicalPixels::new(6.0),
        options_dependent_indent: LogicalPixels::new(20.0),
        options_group_inset: LogicalPixels::new(10.0),
        options_group_heading_start: LogicalPixels::new(8.0),
        options_group_heading_padding: LogicalPixels::new(2.0),
        options_control_outline: LogicalPixels::new(1.0),
        options_grip_size: LogicalPixels::new(12.0),
        options_box_height: LogicalPixels::new(21.0),
        options_number_box_width: LogicalPixels::new(30.0),
        options_step_box_width: LogicalPixels::new(55.0),
        options_step_width: LogicalPixels::new(17.0),
        options_step_arrow_width: LogicalPixels::new(7.0),
        options_step_arrow_height: LogicalPixels::new(4.0),
        options_choice_box_minimum_width: LogicalPixels::new(86.0),
        options_box_label_gap: LogicalPixels::new(12.0),
        options_box_row_gap: LogicalPixels::new(4.0),
        options_list_row_height: LogicalPixels::new(35.0),
        options_list_tool_size: LogicalPixels::new(28.0),
        options_list_tool_gap: LogicalPixels::new(5.0),
        find_window_left_inset: LogicalPixels::new(13.0),
        find_text_box_gap: LogicalPixels::new(4.0),
        find_window_right_inset: LogicalPixels::new(21.0),
        find_page_height: LogicalPixels::new(26.0),
        find_text_box_height: LogicalPixels::new(25.0),
        find_check_box_size: LogicalPixels::new(15.0),
        find_check_box_pitch: LogicalPixels::new(24.0),
        find_label_width: LogicalPixels::new(62.0),
        find_expressions_button_width: LogicalPixels::new(28.0),
        find_button_width: LogicalPixels::new(106.0),
        find_button_height: LogicalPixels::new(23.0),
        find_button_gap: LogicalPixels::new(8.0),
        find_button_pitch: LogicalPixels::new(39.0),
        find_results_filter_box_width: LogicalPixels::new(150.0),
        find_results_group_box_width: LogicalPixels::new(175.0),
        find_results_search_box_width: LogicalPixels::new(200.0),
        find_results_row_height: LogicalPixels::new(19.0),
        find_results_file_width: LogicalPixels::new(150.0),
        find_results_file_minimum_width: LogicalPixels::new(100.0),
        find_results_number_width: LogicalPixels::new(35.0),
        find_results_path_width: LogicalPixels::new(200.0),
        find_results_extension_width: LogicalPixels::new(60.0),
        symbol_results_search_box_width: LogicalPixels::new(196.0),
        symbol_results_project_width: LogicalPixels::new(150.0),
        symbol_results_kind_width: LogicalPixels::new(75.0),
        symbol_results_box_gap: LogicalPixels::new(20.0),
        find_box_width: LogicalPixels::new(280.0),
        find_box_gap: LogicalPixels::new(4.0),
        find_box_line_height: LogicalPixels::new(4.0),
        find_box_text_left: LogicalPixels::new(22.0),
        find_box_text_height: LogicalPixels::new(22.0),
        find_box_text_inset: LogicalPixels::new(6.0),
        find_box_buttons_width: LogicalPixels::new(61.0),
        find_box_new_text_gap: LogicalPixels::new(3.0),
        find_box_caret_height: LogicalPixels::new(16.0),
        find_box_text_button_width: LogicalPixels::new(18.0),
        find_box_arrow_width: LogicalPixels::new(12.0),
        find_box_switch_size: LogicalPixels::new(21.0),
        find_box_button_gap: LogicalPixels::new(2.0),
        find_box_menu_button_width: LogicalPixels::new(14.0),
        find_box_option_size: LogicalPixels::new(20.0),
        find_box_expressions_width: LogicalPixels::new(26.0),
        find_box_place_right: LogicalPixels::new(24.0),
        find_box_place_inset: LogicalPixels::new(4.0),
        find_box_grip_size: LogicalPixels::new(7.0),
        find_box_grip_area: LogicalPixels::new(16.0),
        find_box_text_list_difference: LogicalPixels::new(5.0),
        find_box_text_row_height: LogicalPixels::new(20.0),
        find_box_place_row_height: LogicalPixels::new(18.0),
        git_changes_minimum_width: LogicalPixels::new(250.0),
        git_changes_side_inset: LogicalPixels::new(7.0),
        git_changes_top_inset: LogicalPixels::new(7.0),
        git_changes_bottom_inset: LogicalPixels::new(4.0),
        git_changes_border: LogicalPixels::new(1.0),
        git_changes_branch_box_height: LogicalPixels::new(23.0),
        git_changes_branch_box_arrow_width: LogicalPixels::new(15.0),
        git_changes_branch_box_text_inset: LogicalPixels::new(7.0),
        git_changes_branch_box_text_right_inset: LogicalPixels::new(7.0),
        git_changes_branch_buttons_gap: LogicalPixels::new(4.0),
        git_changes_commits_line_height: LogicalPixels::new(20.0),
        git_changes_commits_gap: LogicalPixels::new(4.0),
        git_changes_commits_icon_gap: LogicalPixels::new(4.0),
        git_changes_message_text_height: LogicalPixels::new(49.0),
        git_changes_message_strip_height: LogicalPixels::new(24.0),
        git_changes_message_text_inset_left: LogicalPixels::new(9.0),
        git_changes_message_text_inset_top: LogicalPixels::new(6.0),
        git_changes_message_issue_size: LogicalPixels::new(14.0),
        git_changes_message_issue_right: LogicalPixels::new(6.0),
        git_changes_commit_gap: LogicalPixels::new(7.0),
        git_changes_commit_button_height: LogicalPixels::new(23.0),
        git_changes_commit_button_arrow_width: LogicalPixels::new(15.0),
        git_changes_commit_button_padding: LogicalPixels::new(10.0),
        git_changes_amend_gap: LogicalPixels::new(13.0),
        git_changes_amend_box: LogicalPixels::new(13.0),
        git_changes_amend_label_gap: LogicalPixels::new(4.0),
        git_changes_sections_gap: LogicalPixels::new(10.0),
        git_changes_section_header_height: LogicalPixels::new(21.0),
        git_changes_section_header_chevron: LogicalPixels::new(16.0),
        git_changes_section_header_text_gap: LogicalPixels::new(4.0),
        git_changes_section_header_button: LogicalPixels::new(18.0),
        git_changes_section_header_right_inset: LogicalPixels::new(10.0),
        git_changes_tree_gap: LogicalPixels::new(2.0),
        git_changes_tree_row_height: LogicalPixels::new(20.0),
        git_changes_tree_indent: LogicalPixels::new(16.0),
        git_changes_section_spacing: LogicalPixels::new(18.0),
        git_changes_empty_section_height: LogicalPixels::new(30.0),
        git_changes_min_tree_rows: 3,
        git_changes_message_bar_padding: LogicalPixels::new(8.0),
        git_changes_message_bar_gap: LogicalPixels::new(6.0),
        git_changes_filter_height: LogicalPixels::new(21.0),
        git_changes_filter_gap: LogicalPixels::new(4.0),
        git_changes_filter_text_inset: LogicalPixels::new(9.0),
        git_changes_filter_glyph_size: LogicalPixels::new(14.0),
        git_changes_filter_glyph_right: LogicalPixels::new(6.0),
        git_changes_filter_text_glyph_gap: LogicalPixels::new(4.0),
        git_changes_list_path_offset: LogicalPixels::new(150.0),
        git_changes_amend_commit_gap: LogicalPixels::new(6.0),
        git_repository_picker_width: LogicalPixels::new(350.0),
        git_repository_picker_maximum_height: LogicalPixels::new(320.0),
        git_repository_picker_spacing: LogicalPixels::new(6.0),
        git_stash_title_size: LogicalPixels::new(18.0),
        git_branch_picker_width: LogicalPixels::new(400.0),
        git_branch_picker_height: LogicalPixels::new(425.0),
        git_branch_picker_status_width: LogicalPixels::new(350.0),
        git_branch_picker_status_height: LogicalPixels::new(320.0),
        git_branch_picker_side_inset: LogicalPixels::new(7.0),
        git_branch_picker_right_inset: LogicalPixels::new(13.0),
        git_branch_picker_filter_height: LogicalPixels::new(22.0),
        git_branch_picker_filter_text_inset: LogicalPixels::new(9.0),
        git_branch_picker_filter_button_gap: LogicalPixels::new(6.0),
        git_branch_picker_new_branch_width: LogicalPixels::new(78.0),
        git_branch_picker_new_branch_height: LogicalPixels::new(23.0),
        git_branch_picker_button_gap: LogicalPixels::new(6.0),
        git_branch_picker_more_width: LogicalPixels::new(16.0),
        git_branch_picker_tabs_height: LogicalPixels::new(31.0),
        git_branch_picker_tabs_left: LogicalPixels::new(15.0),
        git_branch_picker_second_tab_left: LogicalPixels::new(64.0),
        git_branch_picker_tab_line_height: LogicalPixels::new(2.0),
        git_branch_picker_list_line_height: LogicalPixels::new(1.0),
        git_branch_picker_row_height: LogicalPixels::new(26.0),
        git_branch_picker_row_glyph_left: LogicalPixels::new(11.0),
        git_branch_picker_row_highlight_left: LogicalPixels::new(2.0),
        git_branch_picker_row_highlight_right: LogicalPixels::new(18.0),
        git_branch_picker_row_glyph_gap: LogicalPixels::new(4.0),
        git_branch_picker_row_text_right_inset: LogicalPixels::new(4.0),
        git_branch_picker_badge_size: LogicalPixels::new(8.0),
        git_branch_picker_badge_mark: LogicalPixels::new(1.0),
        git_branch_picker_empty_inset: LogicalPixels::new(11.0),
        git_branch_create_dialog_width: LogicalPixels::new(500.0),
        git_branch_create_dialog_height: LogicalPixels::new(239.0),
        git_branch_rename_dialog_width: LogicalPixels::new(484.0),
        git_branch_rename_dialog_height: LogicalPixels::new(111.0),
        git_branch_dialog_top_inset: LogicalPixels::new(8.0),
        git_branch_dialog_bottom_inset: LogicalPixels::new(8.0),
        git_branch_dialog_gap: LogicalPixels::new(3.0),
        git_branch_dialog_line_height: LogicalPixels::new(15.0),
        git_branch_dialog_check_box_gap: LogicalPixels::new(6.0),
        git_branch_dialog_check_box_gap_y: LogicalPixels::new(4.0),
        git_branch_dialog_base_list_max_height: LogicalPixels::new(240.0),
        git_branch_dialog_base_list_min_height: LogicalPixels::new(80.0),
        git_history_left_width: LogicalPixels::new(290.0),
        git_history_divider_width: LogicalPixels::new(3.0),
        git_history_collapsed_width: LogicalPixels::new(24.0),
        git_history_branch_filter_width: LogicalPixels::new(284.0),
        git_history_box_height: LogicalPixels::new(21.0),
        git_history_left_inset: LogicalPixels::new(3.0),
        git_history_tree_left: LogicalPixels::new(20.0),
        git_history_tree_width: LogicalPixels::new(258.0),
        git_history_row_height: LogicalPixels::new(20.0),
        git_history_indent: LogicalPixels::new(16.0),
        git_history_toolbar_height: LogicalPixels::new(24.0),
        git_history_toolbar_separator_height: LogicalPixels::new(18.0),
        git_history_toolbar_button: LogicalPixels::new(22.0),
        git_history_toolbar_button_top: LogicalPixels::new(2.0),
        git_history_filter_width: LogicalPixels::new(200.0),
        git_history_filter_height: LogicalPixels::new(21.0),
        git_history_names_top: LogicalPixels::new(31.0),
        git_history_names_underline_gap: LogicalPixels::new(15.0),
        git_history_names_line: LogicalPixels::new(2.0),
        git_history_headings_height: LogicalPixels::new(18.0),
        git_history_band_height: LogicalPixels::new(19.0),
        git_history_band_gap: LogicalPixels::new(2.0),
        git_history_labels_offset: LogicalPixels::new(5.0),
        git_history_graph_width: LogicalPixels::new(51.0),
        git_history_arrow_width: LogicalPixels::new(25.0),
        git_history_author_width: LogicalPixels::new(74.0),
        git_history_date_width: LogicalPixels::new(75.0),
        git_history_id_width: LogicalPixels::new(87.0),
        git_history_row_inset: LogicalPixels::new(5.0),
        git_history_graph_line: LogicalPixels::new(2.0),
        git_history_graph_ring: LogicalPixels::new(10.0),
        git_history_graph_disc: LogicalPixels::new(12.0),
        git_history_graph_lane: LogicalPixels::new(12.0),
        git_history_label_height: LogicalPixels::new(19.0),
        git_history_label_radius: LogicalPixels::new(3.0),
        git_history_author_picture: LogicalPixels::new(16.0),
        git_history_details_width: LogicalPixels::new(355.0),
        git_history_details_header_height: LogicalPixels::new(24.0),
        git_history_details_inset: LogicalPixels::new(8.0),
        git_history_toolbar_gap: LogicalPixels::new(1.0),
        git_history_gap_tight: LogicalPixels::new(2.0),
        git_history_gap_small: LogicalPixels::new(4.0),
        git_history_gap_medium: LogicalPixels::new(6.0),
        git_history_gap_large: LogicalPixels::new(8.0),
        git_history_label_pad: LogicalPixels::new(3.0),
        git_history_filter_icon_box: LogicalPixels::new(16.0),
        git_history_filter_icon_right: LogicalPixels::new(18.0),
        git_history_filter_text_right: LogicalPixels::new(44.0),
        git_history_labels_width: LogicalPixels::new(177.0),
        git_history_message_min_height: LogicalPixels::new(40.0),
        git_history_message_max_height: LogicalPixels::new(112.0),
        git_history_message_edit_min_height: LogicalPixels::new(60.0),
        git_history_min_left_width: LogicalPixels::new(150.0),
        git_history_max_left_width: LogicalPixels::new(600.0),
        git_history_arrow_inset: LogicalPixels::new(3.0),
        git_history_arrow_half: LogicalPixels::new(4.0),
        git_history_arrow_head: LogicalPixels::new(5.0),
        git_history_arrow_stroke: LogicalPixels::new(1.0),
        navigation_bar_height: LogicalPixels::new(22.0),
        navigation_box_height: LogicalPixels::new(19.0),
        navigation_box_open_height: LogicalPixels::new(21.0),
        navigation_bar_left_inset: LogicalPixels::new(1.0),
        navigation_bar_top_inset: LogicalPixels::new(1.0),
        navigation_box_gap: LogicalPixels::new(5.0),
        navigation_split_gap: LogicalPixels::new(2.0),
        navigation_split_button_width: LogicalPixels::new(18.0),
        navigation_split_scroll_bar_gap: LogicalPixels::new(1.0),
        navigation_box_icon_left: LogicalPixels::new(2.0),
        navigation_box_text_left: LogicalPixels::new(20.0),
        navigation_box_arrow_right: LogicalPixels::new(2.0),
        navigation_box_arrow_width: LogicalPixels::new(6.0),
        navigation_box_arrow_height: LogicalPixels::new(3.0),
        navigation_list_border_width: LogicalPixels::new(1.0),
        navigation_list_padding: LogicalPixels::new(2.0),
        navigation_list_row_height: LogicalPixels::new(21.0),
        navigation_list_max_height: LogicalPixels::new(360.0),
        navigation_list_icon_left: LogicalPixels::new(4.0),
        navigation_list_text_left: LogicalPixels::new(21.0),
        navigation_list_trailing_space: LogicalPixels::new(8.0),
        navigation_list_scroll_bar_width: LogicalPixels::new(19.0),
        navigation_list_scroll_thumb_width: LogicalPixels::new(9.0),
        navigation_list_scroll_min_thumb: LogicalPixels::new(20.0),
        navigation_list_scroll_arrow_width: LogicalPixels::new(9.0),
        navigation_list_scroll_arrow_height: LogicalPixels::new(5.0),
        navigation_list_scroll_arrow_inset: LogicalPixels::new(6.0),
        embedded_editor_frame: LogicalPixels::new(1.0),
        sticky_lines_border: LogicalPixels::new(1.0),
        peek_view_height: LogicalPixels::new(366.0),
        peek_strip_height: LogicalPixels::new(21.0),
        peek_tab_text_inset: LogicalPixels::new(4.0),
        peek_tab_button_gap: LogicalPixels::new(6.0),
        peek_dot_size: LogicalPixels::new(8.0),
        peek_dot_gap: LogicalPixels::new(6.0),
        peek_dot_ring: LogicalPixels::new(1.5),
        peek_dots_right: LogicalPixels::new(376.0),
        peek_definition_bar_width: LogicalPixels::new(4.0),
        containers_list_pane_width: LogicalPixels::new(238.0),
        tool_window_tab_height: LogicalPixels::new(23.0),
        tool_window_tab_text_inset: LogicalPixels::new(6.0),
        containers_name_column_width: LogicalPixels::new(240.0),
        containers_port_column_width: LogicalPixels::new(120.0),
        containers_volume_type_column_width: LogicalPixels::new(80.0),
        containers_volume_path_column_width: LogicalPixels::new(280.0),
        containers_volume_permissions_column_width: LogicalPixels::new(100.0),
        containers_layer_number_column_width: LogicalPixels::new(40.0),
        containers_layer_size_column_width: LogicalPixels::new(80.0),
        diagnostic_ruler_height: LogicalPixels::new(24.0),
        diagnostic_ruler_short_mark: LogicalPixels::new(5.0),
        diagnostic_ruler_long_mark: LogicalPixels::new(9.0),
        diagnostic_ruler_label_gap: LogicalPixels::new(2.0),
        diagnostic_handle_width: LogicalPixels::new(5.0),
        diagnostic_graph_height: LogicalPixels::new(70.0),
        diagnostic_graph_side: LogicalPixels::new(37.0),
        diagnostic_graph_heading_height: LogicalPixels::new(25.0),
        diagnostic_pointer_dot: LogicalPixels::new(7.0),
        diagnostic_legend_dot: LogicalPixels::new(12.0),
        diagnostic_value_dot: LogicalPixels::new(5.0),
        diagnostic_collection_width: LogicalPixels::new(6.0),
        diagnostic_collection_height: LogicalPixels::new(10.0),
        diagnostic_track_height: LogicalPixels::new(23.0),
        diagnostic_bar_height: LogicalPixels::new(14.0),
        diagnostic_bar_edge: LogicalPixels::new(3.0),
        diagnostic_bar_edge_pointed: LogicalPixels::new(5.0),
        diagnostic_splitter_height: LogicalPixels::new(4.0),
        diagnostic_information_height: LogicalPixels::new(28.0),
        diagnostic_summary_heading_height: LogicalPixels::new(23.0),
        diagnostic_summary_link_height: LogicalPixels::new(29.0),
        diagnostic_mark_column_width: LogicalPixels::new(24.0),
        diagnostic_event_column_width: LogicalPixels::new(180.0),
        diagnostic_time_column_width: LogicalPixels::new(70.0),
        diagnostic_duration_column_width: LogicalPixels::new(75.0),
        diagnostic_thread_column_width: LogicalPixels::new(70.0),
        diagnostic_search_box_width: LogicalPixels::new(200.0),
        diagnostic_event_row_height: LogicalPixels::new(19.0),
        diagnostic_graphs_fraction: 0.5,
        // The Memory Profiler is laid out by ourselves (MEMPROF-001).
        memory_profiler_snapshots_fraction: 0.25,
        memory_profiler_chart_fraction: 0.6,
        memory_profiler_groups_fraction: 0.4,
        memory_profiler_side_by_side_width: LogicalPixels::new(1_000.0),
        memory_profiler_list_minimum_height: LogicalPixels::new(120.0),
        memory_profiler_name_column_minimum_width: LogicalPixels::new(200.0),
        memory_profiler_number_column_width: LogicalPixels::new(120.0),
        memory_profiler_time_column_width: LogicalPixels::new(150.0),
        memory_profiler_bar_width: LogicalPixels::new(6.0),
        memory_profiler_bar_height: LogicalPixels::new(56.0),
        memory_profiler_box_width: LogicalPixels::new(220.0),
        memory_profiler_box_height: LogicalPixels::new(24.0),
        memory_profiler_box_gap: LogicalPixels::new(20.0),
        memory_profiler_arrow_size: LogicalPixels::new(8.0),
        memory_profiler_ring_size: LogicalPixels::new(180.0),
        memory_profiler_ring_thickness: LogicalPixels::new(26.0),
        memory_profiler_ring_gap: LogicalPixels::new(2.0),
        memory_profiler_ring_list_width: LogicalPixels::new(240.0),
        memory_profiler_size_column_width: LogicalPixels::new(76.0),
        memory_profiler_mark_size: LogicalPixels::new(10.0),
        memory_profiler_graph_height: LogicalPixels::new(180.0),
        memory_profiler_legend_width: LogicalPixels::new(240.0),
        memory_profiler_collection_height: LogicalPixels::new(8.0),
        memory_profiler_strip_height: LogicalPixels::new(28.0),
        memory_profiler_strip_handle: LogicalPixels::new(5.0),
        memory_profiler_tile_width: LogicalPixels::new(300.0),
        memory_profiler_tile_shades: [1.0, 0.6, 0.3],
        memory_profiler_condition_dialog_width: LogicalPixels::new(400.0),
        memory_profiler_condition_box_width: LogicalPixels::new(90.0),
        memory_profiler_condition_unit_width: LogicalPixels::new(70.0),
        memory_profiler_comparison_height: LogicalPixels::new(14.0),
        memory_profiler_fill_height: LogicalPixels::new(14.0),
        packages_list_fraction: 0.65,
        packages_page_name_size: LogicalPixels::new(15.0),
        packages_heading_size: LogicalPixels::new(18.0),
        packages_package_name_size: LogicalPixels::new(15.0),
        packages_inset: LogicalPixels::new(20.0),
        packages_page_gap: LogicalPixels::new(40.0),
        packages_line_height: LogicalPixels::new(44.0),
        packages_control_gap: LogicalPixels::new(8.0),
        packages_search_box_width: LogicalPixels::new(320.0),
        packages_source_box_width: LogicalPixels::new(120.0),
        packages_row_height: LogicalPixels::new(72.0),
        packages_group_height: LogicalPixels::new(22.0),
        packages_icon_size: LogicalPixels::new(32.0),
        packages_icon_left: LogicalPixels::new(25.0),
        packages_text_left: LogicalPixels::new(72.0),
        packages_check_box_left: LogicalPixels::new(6.0),
        packages_version_height: LogicalPixels::new(25.0),
        packages_version_right: LogicalPixels::new(30.0),
        packages_badge_height: LogicalPixels::new(14.0),
        packages_badge_width: LogicalPixels::new(12.0),
        packages_strip_height: LogicalPixels::new(40.0),
        packages_button_width: LogicalPixels::new(100.0),
        packages_button_height: LogicalPixels::new(24.0),
        packages_details_inset: LogicalPixels::new(24.0),
        packages_label_width: LogicalPixels::new(94.0),
        packages_projects_height: LogicalPixels::new(168.0),
        packages_project_row_height: LogicalPixels::new(20.0),
        packages_project_version_width: LogicalPixels::new(62.0),
        packages_project_level_width: LogicalPixels::new(100.0),
        packages_splitter_width: LogicalPixels::new(4.0),
        packages_text_gap: LogicalPixels::new(10.0),
        packages_text_indent: LogicalPixels::new(20.0),
        packages_large_text_heading: LogicalPixels::new(24.0),
        packages_middle_text_heading: LogicalPixels::new(20.0),
        packages_small_text_heading: LogicalPixels::new(16.0),
        zoom_factor: 1.0,
    }
}

/// Returns the Dark theme's colors of code (THEMEDARK-066 to THEMEDARK-091). Kinds that have no color of their own in
/// Dark (namespaces, fields, properties, events, constants, enum members, labels, range variables, tuple elements and
/// plain directive text, THEMEDARK-071) are left out, so they are drawn in the plain code text color.
fn dark_classification_styles() -> ClassificationStyles {
    ClassificationStyles::new(vec![
        ("keyword", ClassificationStyle { color: ThemeColor::rgb(0x56, 0x9C, 0xD6), is_underlined: false }), // THEMEDARK-066
        ("keyword.control", ClassificationStyle { color: ThemeColor::rgb(0xD8, 0xA0, 0xDF), is_underlined: false }), // THEMEDARK-067
        ("operator", ClassificationStyle { color: ThemeColor::rgb(0xB4, 0xB4, 0xB4), is_underlined: false }), // THEMEDARK-068
        ("operator.overloaded", ClassificationStyle { color: ThemeColor::rgb(0xDC, 0xDC, 0xAA), is_underlined: false }), // THEMEDARK-084
        ("punctuation", ClassificationStyle { color: ThemeColor::rgb(0xDC, 0xDC, 0xDC), is_underlined: false }), // THEMEDARK-069
        ("number", ClassificationStyle { color: ThemeColor::rgb(0xB5, 0xCE, 0xA8), is_underlined: false }),  // THEMEDARK-072
        ("string", ClassificationStyle { color: ThemeColor::rgb(0xD6, 0x9D, 0x85), is_underlined: false }),  // THEMEDARK-073
        ("string.escape", ClassificationStyle { color: ThemeColor::rgb(0xFF, 0xD6, 0x8F), is_underlined: false }), // THEMEDARK-074
        ("comment", ClassificationStyle { color: ThemeColor::rgb(0x57, 0xA6, 0x4A), is_underlined: false }), // THEMEDARK-075
        ("comment.documentation", ClassificationStyle { color: ThemeColor::rgb(0x60, 0x8B, 0x4E), is_underlined: false }), // THEMEDARK-076
        ("comment.documentation.attribute", ClassificationStyle { color: ThemeColor::rgb(0xC8, 0xC8, 0xC8), is_underlined: false }), // THEMEDARK-077
        ("comment.documentation.cdata", ClassificationStyle { color: ThemeColor::rgb(0xE9, 0xD5, 0x85), is_underlined: false }), // THEMEDARK-078
        ("preprocessor.keyword", ClassificationStyle { color: ThemeColor::rgb(0x9B, 0x9B, 0x9B), is_underlined: false }), // THEMEDARK-079
        ("inactive", ClassificationStyle { color: ThemeColor::rgb(0x9B, 0x9B, 0x9B), is_underlined: false }), // THEMEDARK-080
        ("type", ClassificationStyle { color: ThemeColor::rgb(0x4E, 0xC9, 0xB0), is_underlined: false }),    // THEMEDARK-081
        ("type.class", ClassificationStyle { color: ThemeColor::rgb(0x4E, 0xC9, 0xB0), is_underlined: false }), // THEMEDARK-081
        ("type.record", ClassificationStyle { color: ThemeColor::rgb(0x4E, 0xC9, 0xB0), is_underlined: false }), // THEMEDARK-081
        ("type.delegate", ClassificationStyle { color: ThemeColor::rgb(0x4E, 0xC9, 0xB0), is_underlined: false }), // THEMEDARK-081
        ("type.struct", ClassificationStyle { color: ThemeColor::rgb(0x86, 0xC6, 0x91), is_underlined: false }), // THEMEDARK-082
        ("type.record-struct", ClassificationStyle { color: ThemeColor::rgb(0x86, 0xC6, 0x91), is_underlined: false }), // THEMEDARK-082
        ("type.interface", ClassificationStyle { color: ThemeColor::rgb(0xB8, 0xD7, 0xA3), is_underlined: false }), // THEMEDARK-083
        ("type.enum", ClassificationStyle { color: ThemeColor::rgb(0xB8, 0xD7, 0xA3), is_underlined: false }), // THEMEDARK-083
        ("type.parameter", ClassificationStyle { color: ThemeColor::rgb(0xB8, 0xD7, 0xA3), is_underlined: false }), // THEMEDARK-083
        ("method", ClassificationStyle { color: ThemeColor::rgb(0xDC, 0xDC, 0xAA), is_underlined: false }),  // THEMEDARK-084
        ("method.extension", ClassificationStyle { color: ThemeColor::rgb(0xDC, 0xDC, 0xAA), is_underlined: false }), // THEMEDARK-084
        ("variable.local", ClassificationStyle { color: ThemeColor::rgb(0x9C, 0xDC, 0xFE), is_underlined: false }), // THEMEDARK-085
        ("variable.parameter", ClassificationStyle { color: ThemeColor::rgb(0x9C, 0xDC, 0xFE), is_underlined: false }), // THEMEDARK-085
        ("regex.anchor", ClassificationStyle { color: ThemeColor::rgb(0xF9, 0x79, 0xAE), is_underlined: false }), // THEMEDARK-088
        ("regex.character-class", ClassificationStyle { color: ThemeColor::rgb(0x2E, 0xAB, 0xFE), is_underlined: false }), // THEMEDARK-089
        ("regex.group", ClassificationStyle { color: ThemeColor::rgb(0x05, 0xC3, 0xBA), is_underlined: false }), // THEMEDARK-090
        ("json.property-name", ClassificationStyle { color: ThemeColor::rgb(0xDC, 0xDC, 0xAA), is_underlined: false }), // THEMEDARK-091
        ("link", ClassificationStyle { color: ThemeColor::rgb(0x56, 0x9C, 0xD6), is_underlined: true }),     // THEMEDARK-086
    ])
}

#[cfg(test)]
#[path = "../tests/unit/dark_theme.rs"]
mod tests;
