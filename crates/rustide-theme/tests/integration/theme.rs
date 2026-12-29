//! Integration tests for [`Theme`].

use rustide_theme::{LogicalPixels, Theme, ThemeColor, ThemeMetrics};

#[test]
fn dark_when_called_should_return_the_same_theme_every_time() {
    // Act
    let first = Theme::dark();
    let second = Theme::dark();

    // Assert
    assert_eq!(first, second);
    assert!(first.fonts.user_interface_size > LogicalPixels::new(0.0));
    assert_ne!(first.fonts.user_interface_family, "");
}

/// Covers THEMEDARK-103 and THEMEDARK-104: a toolbar button under the pointer and with its list open.
#[test]
fn dark_when_called_should_color_toolbar_buttons_under_the_pointer_and_with_their_list_open() {
    // Act
    let theme = Theme::dark();

    // Assert
    let colors = &theme.colors;
    assert_eq!(colors.highlight_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-103: the hover fill");
    assert_eq!(colors.highlight_border, ThemeColor::rgb(0x70, 0x70, 0x70), "THEMEDARK-103 and THEMEDARK-104: the border");
    assert_eq!(colors.toolbar_split_button_divider, ThemeColor::rgb(0x66, 0x66, 0x66), "THEMEDARK-103: the divider between a split button's parts");
    assert_eq!(colors.menu_fill, ThemeColor::rgb(0x2E, 0x2E, 0x2E), "THEMEDARK-104: the open drop-down fill");
}

/// Covers THEMEDARK-105: the tooltip is a light box with dark text.
#[test]
fn dark_when_called_should_color_tooltips_light_with_dark_text() {
    // Act
    let theme = Theme::dark();

    // Assert
    let colors = &theme.colors;
    assert_eq!(colors.tooltip_fill, ThemeColor::rgb(0xF1, 0xF2, 0xF7));
    assert_eq!(colors.tooltip_border, ThemeColor::rgb(0x76, 0x76, 0x76));
    assert_eq!(colors.tooltip_text, ThemeColor::rgb(0x57, 0x57, 0x57));
    assert!(colors.tooltip_fill.brightness() > colors.tooltip_border.brightness());
    assert!(colors.tooltip_border.brightness() > colors.tooltip_text.brightness());
}

/// Covers THEMEDARK-340: the dark tooltip is the description box, a dark box with light text.
#[test]
fn dark_when_called_should_color_dark_tooltips_as_the_description_box() {
    // Act
    let theme = Theme::dark();

    // Assert
    let colors = &theme.colors;
    let dark_tooltip = [colors.tooltip_dark_fill, colors.tooltip_dark_border, colors.tooltip_dark_text];
    assert_eq!(dark_tooltip, [colors.completion_description_fill, colors.completion_description_border, colors.completion_description_text]);
    assert!(colors.tooltip_dark_text.brightness() > colors.tooltip_dark_fill.brightness());
    assert!(colors.tooltip_dark_fill.brightness() < colors.tooltip_fill.brightness());
}

/// Covers THEMEDARK-341, THEMEDARK-244 and OPTENV-024: the boxes of the options pages, and the border of one with wrong input.
#[test]
fn dark_when_called_should_size_the_boxes_of_the_options_pages() {
    // Act
    let theme = Theme::dark();

    // Assert
    let metrics = &theme.metrics;
    assert_eq!((metrics.options_number_box_width, metrics.options_box_height), (LogicalPixels::new(30.0), LogicalPixels::new(21.0)));
    assert_eq!(metrics.options_box_height.get() + metrics.options_box_row_gap.get(), 25.0, "rows with a box are 25 px apart");
    assert_eq!(metrics.options_box_label_gap, LogicalPixels::new(12.0));
    assert_eq!(metrics.options_choice_box_minimum_width, metrics.options_button_width, "a list is at least as wide as a button");
    assert_eq!(theme.colors.options_wrong_input_border, theme.colors.options_new_mark, "THEMEDARK-244 is one color");
}

/// Covers THEMEDARK-248: how thick the outline of a control on an options page is, and how far the frame of a group stays away from its heading.
#[test]
fn dark_when_called_should_measure_the_outline_of_a_control_and_the_space_around_a_heading_on_the_options_pages() {
    // Act
    let theme = Theme::dark();

    // Assert
    let metrics = &theme.metrics;
    assert_eq!((metrics.options_control_outline, metrics.options_group_heading_padding), (LogicalPixels::new(1.0), LogicalPixels::new(2.0)));
    let between_the_outlines = metrics.options_row_height.get() - 2.0 * metrics.options_control_outline.get();
    assert!(between_the_outlines >= metrics.options_check_box_size.get(), "a check box fits between the outline above it and the one below");
    assert!(metrics.options_group_heading_padding < metrics.options_group_heading_start, "the frame is drawn before the heading");
}

/// Covers QUICKFIND-039: what a box over a text is drawn with grows and shrinks with the text, but its kept width and everything else stay as they are.
#[test]
fn over_text_at_when_given_a_factor_should_scale_only_what_the_box_is_drawn_with() {
    // Arrange
    let plain = Theme::dark();

    for factor in [0.5, 2.0] {
        // Act
        let zoomed = Theme::dark().over_text_at(factor);

        // Assert
        let scaled =
            |theme: &Theme| [theme.metrics.find_box_text_height, theme.metrics.icon_size, theme.metrics.menu_row_height, theme.fonts.user_interface_size];
        assert_eq!(scaled(&zoomed), scaled(&plain).map(|size| LogicalPixels::new(size.get() * factor)), "{factor}");
        assert_eq!(
            (zoomed.metrics.find_box_width, zoomed.metrics.toolbar_row_height),
            (plain.metrics.find_box_width, plain.metrics.toolbar_row_height),
            "{factor}"
        );
        assert_eq!(zoomed.colors, plain.colors, "{factor}");
    }
    assert_eq!(Theme::dark().over_text_at(1.0), plain);
}

/// Covers COMPLETION-109: all sizes of the completion list and its description box follow the zoom, in whole pixels, with 8½ rows at each.
#[test]
fn over_text_at_when_given_a_factor_should_scale_the_completion_list_in_whole_pixels() {
    // Arrange
    let plain = Theme::dark().metrics;

    for factor in [0.2, 0.9, 1.0, 1.35, 2.0, 4.0] {
        // Act
        let zoomed = Theme::dark().over_text_at(factor).metrics;

        // Assert
        let sizes = |metrics: &ThemeMetrics| {
            [
                metrics.completion_row_height,
                metrics.completion_border_width,
                metrics.completion_icon_column_width,
                metrics.completion_icon_size,
                metrics.completion_text_inset,
                metrics.completion_gap_below_line,
                metrics.completion_scroll_bar_width,
                metrics.completion_scroll_thumb_width,
                metrics.completion_filter_bar_height,
                metrics.completion_filter_button_size,
                metrics.completion_filter_button_pitch,
                metrics.completion_expander_separator_width,
                metrics.completion_typed_text_line_width,
                metrics.completion_description_padding_left,
                metrics.completion_description_padding_top,
                metrics.completion_description_padding_right,
                metrics.completion_description_line_height,
            ]
        };
        assert_eq!(sizes(&zoomed), sizes(&plain).map(|size| LogicalPixels::new((size.get() * factor).round().max(1.0))), "{factor}");
        let rows = |metrics: &ThemeMetrics| metrics.completion_rows_max_height.get() / metrics.completion_row_height.get();
        assert!((rows(&zoomed) - rows(&plain)).abs() < 0.01, "{factor}: {} rows", rows(&zoomed));
    }
}

/// Covers THEMEDARK-062 and THEMEDARK-335: the navigation bar's boxes and its drop-down lists.
#[test]
fn dark_when_called_should_color_the_navigation_bar_and_its_lists_as_measured() {
    // Act
    let theme = Theme::dark();

    // Assert
    let colors = &theme.colors;
    assert_eq!(colors.navigation_bar_background, ThemeColor::rgb(0x42, 0x42, 0x42), "THEMEDARK-062");
    assert_eq!(colors.navigation_box_fill, ThemeColor::rgb(0x38, 0x38, 0x38), "THEMEDARK-062");
    assert_eq!(colors.navigation_box_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-062");
    assert_eq!(colors.navigation_box_arrow, ThemeColor::rgb(0xD6, 0xD6, 0xD6), "THEMEDARK-062");
    assert_eq!(colors.navigation_box_open_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-335");
    assert_eq!(colors.navigation_box_open_border, ThemeColor::rgb(0x70, 0x70, 0x70), "THEMEDARK-335");
    assert_eq!(colors.navigation_list_fill, ThemeColor::rgb(0x2E, 0x2E, 0x2E), "THEMEDARK-335");
    assert_eq!(colors.navigation_list_border, ThemeColor::rgb(0x42, 0x42, 0x42), "THEMEDARK-335");
    assert_eq!(colors.navigation_list_text, ThemeColor::rgb(0xD6, 0xD6, 0xD6), "THEMEDARK-335");
    assert_eq!(colors.navigation_list_highlight_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-335");
    assert_eq!(colors.navigation_list_highlight_border, ThemeColor::rgb(0x80, 0x80, 0x80), "THEMEDARK-335");
    assert_eq!(colors.navigation_list_highlight_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA), "THEMEDARK-335");
    assert_eq!(colors.navigation_scroll_arrow, ThemeColor::rgb(0x99, 0x99, 0x99), "THEMEDARK-335");
    assert!(colors.navigation_list_highlight_text.brightness() > colors.navigation_list_text.brightness());
    assert!(colors.navigation_box_open_border.brightness() > colors.navigation_box_open_fill.brightness());
}

/// Covers DOCWELL-020 and DOCWELL-042 to DOCWELL-046: the navigation bar's sizes fit inside each other.
#[test]
fn dark_when_called_should_size_the_navigation_bar_and_its_lists_as_measured() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert_eq!(metrics.navigation_bar_height, LogicalPixels::new(22.0));
    assert_eq!(metrics.navigation_box_height, LogicalPixels::new(19.0));
    assert_eq!(metrics.navigation_box_open_height, LogicalPixels::new(21.0));
    assert_eq!(metrics.navigation_list_row_height, LogicalPixels::new(21.0));
    assert!(metrics.navigation_box_open_height > metrics.navigation_box_height);
    assert!(metrics.navigation_box_open_height < metrics.navigation_bar_height);
    assert!(metrics.navigation_box_text_left.get() > metrics.navigation_box_icon_left.get() + metrics.icon_size.get());
    assert!(metrics.navigation_list_text_left.get() > metrics.navigation_list_icon_left.get() + metrics.icon_size.get());
    assert!(metrics.navigation_list_max_height.get() > metrics.navigation_list_row_height.get() * 16.0);
    assert!(metrics.navigation_list_max_height.get() < metrics.navigation_list_row_height.get() * 18.0);
    assert!(metrics.navigation_list_scroll_bar_width > metrics.navigation_list_scroll_thumb_width);
    assert!(metrics.navigation_list_scroll_arrow_width > metrics.navigation_list_scroll_arrow_height);
}

/// Covers THEMEDARK-380: the split editor's sizes fit the navigation bar and leave a pane room for a row of text above its bottom bar.
#[test]
fn dark_when_called_should_size_the_split_editor_as_measured() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert_eq!(metrics.navigation_split_scroll_bar_gap, LogicalPixels::new(1.0));
    assert!(metrics.navigation_split_scroll_bar_gap < metrics.navigation_split_gap);
}

/// Covers THEMEDARK-042, THEMEDARK-200, THEMEDARK-201 and THEMEDARK-204 to THEMEDARK-206: the build toolbar's boxes, lists and dialogs.
#[test]
fn dark_when_called_should_color_the_debug_toolbar_and_configuration_dialogs() {
    // Act
    let theme = Theme::dark();

    // Assert
    let colors = &theme.colors;
    assert_eq!(colors.toolbar_box_empty_fill, ThemeColor::rgb(0x33, 0x33, 0x33));
    assert_eq!(colors.toolbar_box_empty_border, ThemeColor::rgb(0x3D, 0x3D, 0x3D));
    assert_eq!(colors.toolbar_box_open_border, ThemeColor::rgb(0x70, 0x70, 0x70));
    assert_eq!(colors.grid_fill, ThemeColor::rgb(0x24, 0x24, 0x24));
    assert_eq!(colors.grid_border, ThemeColor::rgb(0x6A, 0x6A, 0x75));
    assert_eq!(colors.grid_line, ThemeColor::rgb(0x3D, 0x3D, 0x3D));
    assert_eq!(colors.grid_heading_fill, ThemeColor::rgb(0x2E, 0x2E, 0x2E));
    assert_eq!(colors.grid_heading_text, ThemeColor::rgb(0xD6, 0xD6, 0xD6));
    assert_eq!(colors.grid_cell_text, ThemeColor::rgb(0xFA, 0xFA, 0xFA));
    assert_eq!(colors.dialog_check_box_disabled, ThemeColor::rgb(0x5C, 0x5C, 0x5C));
    let metrics = &theme.metrics;
    assert_eq!(metrics.configuration_box_width, LogicalPixels::new(65.0));
    assert_eq!(metrics.platform_box_width, LogicalPixels::new(110.0));
    assert_eq!(metrics.toolbar_list_row_height, LogicalPixels::new(19.0));
    assert_eq!(metrics.configuration_grid_row_height, LogicalPixels::new(25.0));
    assert_eq!(metrics.tooltip_line_height, LogicalPixels::new(20.0));
    assert_eq!(metrics.configuration_dialog_label_gap, LogicalPixels::new(3.0));
    assert_eq!(metrics.configuration_dialog_inner_gap, LogicalPixels::new(2.0));
    assert_eq!(metrics.configuration_dialog_arrow_inset, LogicalPixels::new(4.0));
    assert_eq!(metrics.configuration_grid_check_cell_padding, LogicalPixels::new(3.0));
}

/// Covers THEMEDARK-336 and THEMEDARK-337: the strip of the groups in a list, the expander and the guide stand inside each other as measured.
#[test]
fn dark_when_called_should_place_the_groups_and_the_guide_of_a_list_as_measured() {
    // Act
    let theme = Theme::dark();

    // Assert
    let metrics = &theme.metrics;
    assert_eq!(theme.colors.list_guide, ThemeColor::rgb(0x66, 0x66, 0x66), "THEMEDARK-337");
    assert_eq!(theme.colors.found_name_fill, ThemeColor::rgb(0x0E, 0x45, 0x83), "FINDREF-008");
    assert_eq!(metrics.list_group_indent, LogicalPixels::new(62.0), "THEMEDARK-336");
    assert_eq!(metrics.list_expander_left, LogicalPixels::new(6.0), "THEMEDARK-336");
    assert_eq!(metrics.list_guide_left, LogicalPixels::new(49.0), "THEMEDARK-337");
    assert_eq!(metrics.list_guide_width, LogicalPixels::new(4.0), "THEMEDARK-337");
    assert!(metrics.list_expander_left.get() + metrics.icon_size.get() < metrics.list_guide_left.get(), "the guide stands behind the expander");
    assert!(metrics.list_guide_left.get() + metrics.list_guide_width.get() < metrics.list_group_indent.get(), "the guide stands inside the strip");
    assert!(theme.colors.list_guide.brightness() < theme.colors.text_primary.brightness(), "the guide is dimmer than the text beside it");
}

/// Covers THEMEDARK-482: the names of groups inside groups begin before the columns, which make room for the first level.
#[test]
fn dark_when_called_should_place_the_names_of_nested_groups_before_the_columns_as_measured() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert_eq!(metrics.list_nested_expander_left, LogicalPixels::new(7.0));
    assert_eq!(metrics.list_nested_columns_left, LogicalPixels::new(25.0));
    assert!(metrics.list_nested_expander_left.get() + metrics.icon_size.get() < metrics.list_nested_columns_left.get(), "the name begins before the columns");
}

/// Covers THEMEDARK-339: the search box and the Project column of the results of Go To Implementation are as wide as measured, and its number columns as
/// wide as those of the results of Find in Files.
#[test]
fn dark_when_called_should_size_the_results_of_go_to_implementation_as_measured() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert_eq!(metrics.symbol_results_search_box_width, LogicalPixels::new(196.0));
    assert_eq!(metrics.symbol_results_project_width, LogicalPixels::new(150.0));
    assert!(metrics.symbol_results_search_box_width > metrics.toolbar_search_box_minimum_width, "the box can still shrink");
    assert!(metrics.symbol_results_project_width > metrics.find_results_number_width);
    assert!(metrics.symbol_results_kind_width > metrics.find_results_number_width, "FINDREF-010: the longest kind has room");
    assert!(metrics.symbol_results_box_gap > LogicalPixels::new(0.0), "FINDREF-011: the box stands below the pointer");
}

/// Covers THEMEDARK-721: the column for the marks of the Call Stack is as wide as measured and holds one icon, and Language is narrower than what Name gets.
#[test]
fn dark_when_called_should_size_the_call_stack_as_measured() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert_eq!(metrics.call_stack_mark_width, LogicalPixels::new(17.0));
    assert_eq!(metrics.call_stack_search_box_width, LogicalPixels::new(222.0));
    assert!(metrics.call_stack_mark_width < metrics.call_stack_language_width, "the marks need the least room");
}

/// Covers THEMEDARK-725: the box for a call is wider than those for a process and a thread.
#[test]
fn dark_when_called_should_give_the_box_of_the_call_the_most_room() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert!(metrics.stack_frame_box_width > metrics.session_box_width, "{:?}", metrics.session_box_width);
}

/// Covers THEMEDARK-724: the mark of the window Processes needs the least room, and a name gets more than the short texts.
#[test]
fn dark_when_called_should_size_the_window_processes_by_its_texts() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    let short = [metrics.processes_id_width, metrics.processes_state_width, metrics.processes_kind_width];
    assert!(short.iter().all(|width| *width > metrics.processes_mark_width && *width < metrics.processes_name_width), "{short:?}");
}

/// Covers THEMEDARK-640 to THEMEDARK-642: the columns and the boxes of Exception Settings are as wide as measured, and the box of a row fits the row.
#[test]
fn dark_when_called_should_size_exception_settings_as_measured() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert_eq!(metrics.exception_settings_break_width, LogicalPixels::new(933.0));
    assert_eq!(metrics.exception_settings_conditions_width, LogicalPixels::new(466.0));
    assert_eq!(metrics.exception_settings_search_box_width, LogicalPixels::new(776.0));
    assert_eq!(metrics.list_check_box_size, LogicalPixels::new(12.0));
    assert!(metrics.exception_settings_conditions_width > metrics.exception_settings_actions_width, "the hidden column is the narrowest");
    assert!(metrics.exception_settings_name_box_width < metrics.exception_settings_break_width, "a name is typed over the names");
    assert!(metrics.list_check_box_size < metrics.list_row_height, "the box fits its row");
    assert!(metrics.list_check_box_gap < metrics.list_check_box_size, "the text belongs to its box");
}

/// Covers THEMEDARK-660 to THEMEDARK-662: the columns, the search box and the dialogs of the Breakpoints window are as wide as measured, and the hidden
/// column has room for a path.
#[test]
fn dark_when_called_should_size_the_breakpoints_window_as_measured() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert_eq!(metrics.breakpoints_name_width, LogicalPixels::new(218.0));
    assert_eq!(metrics.breakpoints_labels_width, LogicalPixels::new(204.0));
    assert_eq!(metrics.breakpoints_condition_width, LogicalPixels::new(237.0));
    assert_eq!(metrics.breakpoints_hit_count_width, LogicalPixels::new(79.0));
    assert_eq!(metrics.breakpoints_search_box_width, LogicalPixels::new(296.0));
    assert_eq!(metrics.breakpoints_dialog_width, LogicalPixels::new(790.0));
    assert!(metrics.breakpoints_file_width > metrics.breakpoints_name_width, "a path is longer than the name at its end");
    assert!(metrics.breakpoints_search_box_width > metrics.toolbar_search_box_minimum_width, "the box can still shrink");
}

/// Covers THEMEDARK-810: a path needs more room than a name, and a line number less, and the mark can be told from that of a breakpoint.
#[test]
fn dark_when_bookmarks_are_drawn_should_have_columns_that_fit_and_a_mark_of_their_own() {
    // Arrange, Act
    let Theme { metrics, colors, .. } = Theme::dark();

    // Assert
    assert!(metrics.bookmarks_file_width > metrics.bookmarks_name_width, "a path is longer than a name");
    assert!(metrics.bookmarks_line_width < metrics.bookmarks_name_width, "a line number is shorter than a name");
    assert_ne!(colors.bookmark_scroll_bar, colors.breakpoint_scroll_bar);
}

/// Covers THEMEDARK-311 and THEMEDARK-700 to THEMEDARK-702: a value that changed is red, and the columns and the boxes of the variables windows are as wide
/// as measured.
#[test]
fn dark_when_called_should_color_and_size_the_variables_windows_as_measured() {
    // Act
    let theme = Theme::dark();
    let metrics = theme.metrics;

    // Assert
    assert_eq!(theme.colors.changed_value_text, ThemeColor::rgb(0xF7, 0xA1, 0xA1));
    assert_eq!(metrics.variables_name_width, LogicalPixels::new(618.0));
    assert_eq!(metrics.variables_search_box_width, LogicalPixels::new(222.0));
    assert_eq!(metrics.variables_depth_box_width, LogicalPixels::new(40.0));
    assert!(metrics.variables_value_width > metrics.variables_name_width, "a value has more room than its name");
}

/// Covers THEMEDARK-703: Quick Watch is as large as measured, and its parts fit into the smallest dialog.
#[test]
fn dark_when_called_should_size_quick_watch_as_measured() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert_eq!((metrics.quick_watch_width, metrics.quick_watch_height), (LogicalPixels::new(988.0), LogicalPixels::new(595.0)));
    assert_eq!((metrics.quick_watch_button_width, metrics.quick_watch_button_height), (LogicalPixels::new(100.0), LogicalPixels::new(26.0)));
    assert_eq!((metrics.quick_watch_name_width, metrics.quick_watch_value_width), (LogicalPixels::new(313.0), LogicalPixels::new(457.0)));
    let around = metrics.quick_watch_inset.get() * 2.0;
    assert!(around + metrics.quick_watch_name_width.get() + metrics.quick_watch_value_width.get() < metrics.quick_watch_width.get(), "Type has room");
    let beside_box = around + metrics.quick_watch_box_gap.get() + metrics.quick_watch_button_width.get();
    assert!(beside_box < metrics.quick_watch_minimum_width.get() && metrics.quick_watch_minimum_width < metrics.quick_watch_width);
    let buttons = around + metrics.quick_watch_button_height.get() * 3.0 + metrics.quick_watch_button_gap.get() * 3.0;
    assert!(buttons < metrics.quick_watch_minimum_height.get() && metrics.quick_watch_minimum_height < metrics.quick_watch_height);
}

/// Covers THEMEDARK-730 to THEMEDARK-740: the parts of Diagnostic Tools have the measured colors and sizes, and what lies inside another part fits it.
#[test]
fn dark_when_called_should_draw_diagnostic_tools_as_measured() {
    // Act
    let theme = Theme::dark();

    // Assert
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    assert_eq!(colors.diagnostic_area, ThemeColor::rgb(0x57, 0x7B, 0x8C), "THEMEDARK-734");
    assert_eq!(colors.diagnostic_collection, ThemeColor::rgb(0xFC, 0xCB, 0x58), "THEMEDARK-735");
    assert_eq!(metrics.diagnostic_ruler_height, LogicalPixels::new(24.0), "THEMEDARK-730");
    assert_eq!(metrics.diagnostic_graph_height, LogicalPixels::new(70.0), "THEMEDARK-733");
    assert!(colors.diagnostic_graph.brightness() > colors.diagnostic_area.brightness(), "the line stands out from the area");
    assert!(colors.diagnostic_grid_over_area.brightness() > colors.diagnostic_area.brightness(), "the grid can be seen over the area");
    assert!(metrics.diagnostic_ruler_short_mark < metrics.diagnostic_ruler_long_mark);
    assert!(metrics.diagnostic_ruler_long_mark < metrics.diagnostic_ruler_height);
    assert!(metrics.diagnostic_bar_edge_pointed < metrics.diagnostic_bar_height && metrics.diagnostic_bar_height < metrics.diagnostic_track_height);
    assert!(metrics.diagnostic_collection_height < metrics.diagnostic_graph_height);
}

/// Covers THEMEDARK-480: the boxes of the Task List's toolbar and its columns are as wide as measured, and the hidden columns have room for what they show.
#[test]
fn dark_when_called_should_size_the_task_list_as_measured() {
    // Act
    let metrics = Theme::dark().metrics;

    // Assert
    assert_eq!(metrics.task_list_scope_box_width, LogicalPixels::new(150.0));
    assert_eq!(metrics.task_list_search_box_width, LogicalPixels::new(200.0));
    assert_eq!(metrics.task_list_priority_width, LogicalPixels::new(38.0));
    assert_eq!(metrics.task_list_project_width, LogicalPixels::new(150.0));
    assert_eq!(metrics.task_list_file_width, LogicalPixels::new(150.0));
    assert_eq!(metrics.task_list_line_width, LogicalPixels::new(50.0));
    assert_eq!(metrics.task_list_path_width, LogicalPixels::new(300.0));
    assert_eq!(metrics.task_list_column_width, LogicalPixels::new(60.0));
    assert!(metrics.task_list_search_box_width > metrics.toolbar_search_box_minimum_width, "the box can still shrink");
    assert!(metrics.task_list_priority_width > metrics.icon_size, "the glyph of the priority fits its column");
    assert!(metrics.task_list_path_width > metrics.task_list_file_width, "a path is longer than the name at its end");
}
