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
    /// The least width or height that a splitter leaves a docked pane or the document area, with its border lines (DOCK-019).
    pub smallest_pane_size: LogicalPixels,
    /// The part of the window's width a tool window pane docked at a side takes by default, from 0 to 1.
    pub side_pane_width_fraction: f32,
    /// The strips of auto-hidden tool window tabs at the bottom and right.
    pub auto_hide_strip: LogicalPixels,
    /// The border line around a tool window's pane (DOCK-001).
    pub pane_border_width: LogicalPixels,
    /// The splitter beside a window that is slid into view at the bottom, right or top edge (DOCK-060).
    pub slid_out_splitter_width: LogicalPixels,
    /// The splitter beside a window that is slid into view at the left edge (DOCK-060).
    pub slid_out_left_splitter_width: LogicalPixels,
    /// The least width or height of a window that is slid into view, with its border lines (DOCK-060).
    pub slid_out_smallest_size: LogicalPixels,
    /// How much of what lies behind such a window stays visible beyond its splitter, however large it is (DOCK-060).
    pub slid_out_visible_behind: LogicalPixels,
    /// The least width of a floating tool window inside the main window (DOCK-070). Its least height is that of a window that is slid into view.
    pub floating_panel_smallest_width: LogicalPixels,
    /// The status bar.
    pub status_bar_height: LogicalPixels,
    /// Where the status bar's message begins, from the window's left edge (MAINWIN-034).
    pub status_bar_message_left: LogicalPixels,
    /// The least space after that message (MAINWIN-046).
    pub status_bar_message_gap: LogicalPixels,
    /// How much room the message keeps while items can still leave (MAINWIN-048).
    pub status_bar_message_smallest_width: LogicalPixels,
    /// The space between what runs and the items at its right in a wide window (MAINWIN-047).
    pub status_bar_running_gap: LogicalPixels,
    /// The least such space, which a narrower window has from the start (MAINWIN-047).
    pub status_bar_running_smallest_gap: LogicalPixels,
    /// How wide a window is at least that counts as wide for that (MAINWIN-047).
    pub status_bar_running_wide_window: LogicalPixels,
    /// The space on each side of a status bar item, half the gap between two items (GITBAR-002).
    pub status_bar_item_padding: LogicalPixels,
    /// The space between the icon and the text of a status bar item (GITBAR-002).
    pub status_bar_item_icon_gap: LogicalPixels,
    /// The width of the triangle of a status bar item that opens something (GITBAR-002).
    pub status_bar_triangle_width: LogicalPixels,
    /// The height of that triangle (GITBAR-002).
    pub status_bar_triangle_height: LogicalPixels,
    /// The space before that triangle (GITBAR-002).
    pub status_bar_triangle_gap: LogicalPixels,
    /// The width of a progress bar in the status bar (BUILD-054).
    pub status_bar_progress_width: LogicalPixels,
    /// The height of a progress bar in the status bar (BUILD-054).
    pub status_bar_progress_height: LogicalPixels,
    /// The diameter of the warning dot on the icon of a status bar item (THEMEDARK-301).
    pub status_bar_warning_dot_size: LogicalPixels,
    /// A tool window's title bar, including the empty room above its title (DOCK-003).
    pub tool_window_title_height: LogicalPixels,
    /// The accent line under the selected tab of a tool window pane (DOCK-073), and the empty room above the title of a tool window (DOCK-003).
    pub accent_line_height: LogicalPixels,
    /// A tool window's toolbar band.
    pub tool_window_toolbar_height: LogicalPixels,
    /// The space before the first and after the last control of that band.
    pub tool_window_toolbar_inset: LogicalPixels,
    /// A toolbar button.
    pub toolbar_button_width: LogicalPixels,
    /// A search box.
    pub search_box_height: LogicalPixels,
    /// The space between a tool window's sides and its search box.
    pub search_box_inset: LogicalPixels,
    /// The space between a search box's border and its text.
    pub search_box_text_inset: LogicalPixels,
    /// The height of a search box's caret and of the fill behind its selected text (THEMEDARK-116).
    pub search_box_caret_height: LogicalPixels,
    /// The button at the right end of a search box, which shows a magnifier or a cross.
    pub search_box_button_width: LogicalPixels,
    /// The button after it, which opens the option list.
    pub search_box_options_button_width: LogicalPixels,
    /// The thickness of the line over a search box's bottom edge while a search runs.
    pub search_progress_height: LogicalPixels,
    /// The part of a search box's width that the line over its bottom edge takes while a search runs, from 0 to 1.
    pub search_progress_width_fraction: f32,
    /// How far a search box's option list ends before the box does.
    pub search_option_list_end_gap: LogicalPixels,
    /// A search box's option list, with its border.
    pub search_option_list_height: LogicalPixels,
    /// The heading of the option list.
    pub search_option_heading_height: LogicalPixels,
    /// The space above the heading's text, inside its height.
    pub search_option_heading_top: LogicalPixels,
    /// The space between the option list's border and its heading.
    pub search_option_heading_inset: LogicalPixels,
    /// An option of the option list.
    pub search_option_row_height: LogicalPixels,
    /// The space between the border of a highlighted option and its check box.
    pub search_option_box_inset: LogicalPixels,
    /// The space between an option's check box and its label.
    pub search_option_label_gap: LogicalPixels,
    /// The fill behind the part of a name that a search found.
    pub search_match_height: LogicalPixels,
    /// The space between a search box and the message that nothing matches.
    pub search_message_top: LogicalPixels,
    /// The width of a check box.
    pub check_box_width: LogicalPixels,
    /// The height of a check box.
    pub check_box_height: LogicalPixels,
    /// A tree row.
    pub tree_row_height: LogicalPixels,
    /// The indentation of each tree level.
    pub tree_indent: LogicalPixels,
    /// The width of a button at the right end of a tree row (GITCHANGES-052).
    pub tree_row_button_width: LogicalPixels,
    /// The width of the column of letters at the right end of a row, which keeps the letters in line and the buttons in their places (GITCHANGES-048).
    pub tree_row_letter_slot: LogicalPixels,
    /// The thickness of the line through a struck-through text (GITCHANGES-048).
    pub tree_row_strikethrough: LogicalPixels,
    /// The width of the status glyph slot of a tree row, which stays empty while a row has no status (SETREE-008, GITLINK-022).
    pub tree_status_slot_width: LogicalPixels,
    /// The size a status glyph is drawn at inside that slot (GITLINK-020).
    pub tree_status_glyph_size: LogicalPixels,
    /// An icon.
    pub icon_size: LogicalPixels,
    /// A row of a drop-down or context menu.
    pub menu_row_height: LogicalPixels,
    /// How far below the top of its row the text of one is, inside the frame of the row.
    pub menu_row_text_top: LogicalPixels,
    /// The icon column of a menu.
    pub menu_icon_column: LogicalPixels,
    /// The space between the longest label and the shortcut column of a menu.
    pub menu_shortcut_gap: LogicalPixels,
    /// The space after the longest shortcut of a menu.
    pub menu_trailing_space: LogicalPixels,
    /// A menu separator's slot.
    pub menu_separator_height: LogicalPixels,
    /// The space between the border of a menu and its first and last rows.
    pub menu_vertical_padding: LogicalPixels,
    /// How high the tab with the title of a menu is (THEMEDARK-811, as the five below).
    pub titled_menu_tab_height: LogicalPixels,
    /// How far the title is from the border of its tab.
    pub titled_menu_tab_inset: LogicalPixels,
    /// How wide a menu with a title is at least.
    pub titled_menu_least_width: LogicalPixels,
    /// The room before the rows of such a menu, in place of the icon column.
    pub titled_menu_icon_column: LogicalPixels,
    /// The space between the border of such a menu and its first and last rows.
    pub titled_menu_vertical_padding: LogicalPixels,
    /// The space between such a menu and the box beside it.
    pub titled_menu_side_gap: LogicalPixels,
    /// A menu's shadow.
    pub menu_shadow: LogicalPixels,
    /// The height of the tab strip of a tool window group (DOCK-005).
    pub tab_strip_height: LogicalPixels,
    /// How far the pointer pulls a tab away from that strip before its window comes out (DOCK-063).
    pub tab_pull_distance: LogicalPixels,
    /// How far from its upper edge a floating window or a dialog is resized; below that its title bar moves it (DOCK-078).
    pub floating_window_top_border: LogicalPixels,
    /// The space on each side of a tab's label, half the gap between two labels.
    pub tab_padding: LogicalPixels,
    /// The side of a square dock target.
    pub dock_target_size: LogicalPixels,
    /// The gap between dock targets in the cross.
    pub dock_target_gap: LogicalPixels,
    /// The margin of the plate around the cross of dock targets.
    pub dock_plate_margin: LogicalPixels,
    /// How far the diagonal across each inner corner of the cross's plate reaches along the two arms beside it.
    pub dock_plate_corner_cut: LogicalPixels,
    /// The radius of a dock target's corners.
    pub dock_target_corner_radius: LogicalPixels,
    /// The distance of the glyph on a dock target from the target's edges.
    pub dock_glyph_inset: LogicalPixels,
    /// The thickness of the lines in the glyph on a dock target, and the side of the dots in its dotted line.
    pub dock_glyph_line: LogicalPixels,
    /// The height of the title strip in the glyph on a dock target.
    pub dock_glyph_title_strip: LogicalPixels,
    /// The size of the arrow on a dock target, in the direction it points to.
    pub dock_arrow_depth: LogicalPixels,
    /// The size of the arrow on a dock target, across the direction it points to.
    pub dock_arrow_length: LogicalPixels,
    /// The distance of an edge dock target from the edge of the area that holds the panes.
    pub edge_target_inset: LogicalPixels,
    /// The width of the drop preview's border.
    pub drop_preview_border: LogicalPixels,
    /// The thickness of the bar that marks an auto-hide tab, on the strip's outer side (DOCK-039).
    pub auto_hide_tab_bar: LogicalPixels,
    /// The gap between neighboring auto-hide tabs (DOCK-040).
    pub auto_hide_tab_gap: LogicalPixels,
    /// How far an auto-hide tab's label baseline sits from the strip's inner edge (DOCK-039).
    pub auto_hide_label_baseline: LogicalPixels,
    /// The height of the document tab strip (DOCWELL-002).
    pub document_tab_height: LogicalPixels,
    /// The thickness of the line in the tab color under the tab strip (DOCWELL-002).
    pub document_tab_line: LogicalPixels,
    /// The gap between neighboring document tabs, and before the first one (DOCWELL-003).
    pub document_tab_gap: LogicalPixels,
    /// How far a tab's label starts from the tab's left edge (DOCWELL-005, DOCWELL-006).
    pub document_tab_label_inset: LogicalPixels,
    /// The width of an inactive tab's stripe in the tab color (DOCWELL-006).
    pub document_tab_stripe: LogicalPixels,
    /// The gap between a tab's label and its buttons, and between the buttons (DOCWELL-005).
    pub document_tab_button_gap: LogicalPixels,
    /// The space after a tab's close button (DOCWELL-005).
    pub document_tab_end_padding: LogicalPixels,
    /// The frame background between two rows of document tabs (DOCWELL-035).
    pub document_tab_row_gap: LogicalPixels,
    /// The side of the square behind a tab strip button while its list is open (DOCWELL-028).
    pub tab_strip_pressed_button: LogicalPixels,
    /// The width of the bar over the triangle of the tab list button (THEMEDARK-063, DOCWELL-015).
    pub tab_list_bar_width: LogicalPixels,
    /// The height of that bar (THEMEDARK-063).
    pub tab_list_bar_height: LogicalPixels,
    /// The space above that bar in the square of the button, which leaves 2 px between it and the triangle (THEMEDARK-063).
    pub tab_list_bar_top: LogicalPixels,
    /// A row of the document tab list (DOCWELL-030).
    pub document_tab_list_row_height: LogicalPixels,
    /// The fill inside the tab list's border before the row stripes, and around the rows (DOCWELL-030).
    pub document_tab_list_inset: LogicalPixels,
    /// The space between a tab list row's stripe and its file type glyph (DOCWELL-030).
    pub document_tab_list_glyph_gap: LogicalPixels,
    /// Where the names of the tab list start, from its left border (DOCWELL-029).
    pub document_tab_list_name_left: LogicalPixels,
    /// The room after the longest name of the tab list (DOCWELL-029).
    pub document_tab_list_trailing_space: LogicalPixels,
    /// From the middle of the close cross in a row of the tab list to the right side of the row's frame (THEMEDARK-064, DOCWELL-032).
    pub document_tab_list_cross_right: LogicalPixels,
    /// The width of the tab list's shadow (DOCWELL-029).
    pub document_tab_list_shadow: LogicalPixels,
    /// The width of the margin with notes left of a text (GITLINK-040).
    pub editor_notes_margin: LogicalPixels,
    /// The distance between the texts of a note there and around them (GITLINK-040).
    pub editor_notes_margin_gap: LogicalPixels,
    /// The width of the editor's indicator margin.
    pub editor_indicator_margin: LogicalPixels,
    /// The width of the editor's inheritance margin, and the side of the hover box of its icons (INHERIT-001, INHERIT-007).
    pub editor_inheritance_margin: LogicalPixels,
    /// The thickness of the border of the hover box of an inheritance margin icon (INHERIT-007).
    pub editor_inheritance_border: LogicalPixels,
    /// How far the middle of the glyph of the quick actions is left of the middle of the outlining margin (QUICKACT-002).
    pub editor_quick_action_distance: LogicalPixels,
    /// The width of the framed glyph of the quick actions, with its arrow (QUICKACT-004).
    pub editor_quick_action_box_width: LogicalPixels,
    /// The height of that frame.
    pub editor_quick_action_box_height: LogicalPixels,
    /// The thickness of that frame.
    pub editor_quick_action_border: LogicalPixels,
    /// The height of a row in the menu of the quick actions (QUICKACT-007).
    pub quick_action_menu_row_height: LogicalPixels,
    /// How far below the top of its row the text of one is, which puts it in the middle (QUICKACT-007).
    pub quick_action_menu_row_text_top: LogicalPixels,
    /// The height of the slot with the line between two groups of that menu.
    pub quick_action_menu_separator_height: LogicalPixels,
    /// The room left of the labels of that menu, which has no icons.
    pub quick_action_menu_icon_column: LogicalPixels,
    /// The room behind its longest label, in front of the arrow of a submenu.
    pub quick_action_menu_label_gap: LogicalPixels,
    /// The side of the framed arrow in the row that has a preview beside it (QUICKACT-010).
    pub quick_action_arrow_size: LogicalPixels,
    /// How wide the preview of a quick action is at least.
    pub quick_action_preview_least_width: LogicalPixels,
    /// How far the ground of the code in the preview is from its frame.
    pub quick_action_preview_inset: LogicalPixels,
    /// How far the fill of a changed line in the preview is from the end of that ground, and how much room is above and below the code.
    pub quick_action_preview_code_inset: LogicalPixels,
    /// How far the code in the preview is from the left end of its ground. The signs stand before it.
    pub quick_action_preview_code_left: LogicalPixels,
    /// The room around the heading of the preview.
    pub quick_action_preview_heading_inset: LogicalPixels,
    /// The room between the parts of that heading.
    pub quick_action_preview_heading_gap: LogicalPixels,
    /// The gap between the glyph of the quick actions at the pointer and the box that tells what is wrong there (QUICKACT-005).
    pub quick_action_pointer_gap: LogicalPixels,
    /// The gap between the last message in that box and the link to the quick actions.
    pub quick_action_link_gap: LogicalPixels,
    /// The selection margin between the line numbers and the change mark column (EDITOR-002, EDITOR-009).
    pub editor_line_number_gap: LogicalPixels,
    /// The width of the change mark column.
    pub editor_change_mark_width: LogicalPixels,
    /// The thickness of the outline of a hollow change mark (EDITOR-008).
    pub editor_change_mark_border: LogicalPixels,
    /// The distance between the diagonal stripes of a changed-line mark (EDITOR-133).
    pub editor_change_mark_stripe_period: LogicalPixels,
    /// The thickness of each diagonal stripe of a changed-line mark (EDITOR-133).
    pub editor_change_mark_stripe_thickness: LogicalPixels,
    /// The width of the triangle that marks deleted lines (EDITOR-133).
    pub editor_change_mark_triangle_width: LogicalPixels,
    /// The height of the triangle that marks deleted lines (EDITOR-133).
    pub editor_change_mark_triangle_height: LogicalPixels,
    /// The width of the change marks in the vertical scroll bar (EDITOR-038).
    pub editor_change_mark_scroll_width: LogicalPixels,
    /// The least height of a change mark in the vertical scroll bar (EDITOR-038).
    pub editor_change_mark_scroll_min_height: LogicalPixels,
    /// The width of the strip with the signs beside the lines of a comparison that differ (COMPARE-031).
    pub comparison_sign_strip_width: LogicalPixels,
    /// How far that strip is from the text (COMPARE-031).
    pub comparison_sign_strip_gap: LogicalPixels,
    /// The thickness of the border of the marked words of a comparison (COMPARE-032).
    pub comparison_word_border_width: LogicalPixels,
    /// The thickness of the slanted lines where one text of a comparison has no line (COMPARE-033).
    pub comparison_filler_line_width: LogicalPixels,
    /// The distance between those lines, from left to right.
    pub comparison_filler_line_distance: LogicalPixels,
    /// The height of the toolbar of the merge editor.
    pub merge_toolbar_height: LogicalPixels,
    /// The height of the line of counts below it.
    pub merge_counts_height: LogicalPixels,
    /// The width of the two buttons in that line.
    pub merge_counts_button_width: LogicalPixels,
    /// The height of the heading above each text.
    pub merge_heading_height: LogicalPixels,
    /// The sides of the check box in a heading.
    pub merge_heading_box: LogicalPixels,
    /// The sides of the check box of a block.
    pub merge_block_box: LogicalPixels,
    /// The width of the strip that these check boxes are in.
    pub merge_box_strip_width: LogicalPixels,
    /// How far things in the lines above the texts are from the edges and from each other.
    pub merge_inset: LogicalPixels,
    /// The thickness of the splitters between the texts.
    pub merge_splitter_width: LogicalPixels,
    /// The height of the bar above a text with conflicts.
    pub merge_conflict_bar_height: LogicalPixels,
    /// The height of the upper line of a comparison (COMPARE-010).
    pub comparison_upper_line_height: LogicalPixels,
    /// The least height of the mark of a difference in the scroll bar.
    pub comparison_scroll_mark_height: LogicalPixels,
    /// The thickness of the border above and below such a mark.
    pub comparison_scroll_mark_border: LogicalPixels,
    /// The width of the overview margin of a comparison (COMPARE-092).
    pub comparison_overview_width: LogicalPixels,
    /// The width of each of the two columns in it.
    pub comparison_overview_column_width: LogicalPixels,
    /// The room left of each column.
    pub comparison_overview_column_gap: LogicalPixels,
    /// The room above and below the columns.
    pub comparison_overview_column_inset: LogicalPixels,
    /// The least height of a mark in a column.
    pub comparison_overview_mark_height: LogicalPixels,
    /// The thickness of the frame around what is in view.
    pub comparison_overview_frame_thickness: LogicalPixels,
    /// How far the outer edge of the frame is from the columns at the sides.
    pub comparison_overview_frame_room: LogicalPixels,
    /// How far the outer edge of the frame is above and below the lines in view.
    pub comparison_overview_frame_room_above: LogicalPixels,
    /// The radius of the corners of the frame.
    pub comparison_overview_frame_radius: LogicalPixels,
    /// The least height that the frame stands for in a column.
    pub comparison_overview_frame_height: LogicalPixels,
    /// The height of the ground of a number of lines in it.
    pub comparison_line_count_height: LogicalPixels,
    /// The room left and right of the number on that ground, and after the ground.
    pub comparison_line_count_inset: LogicalPixels,
    /// The width of a comparison below which the numbers of lines are left out.
    pub comparison_least_width_with_line_counts: LogicalPixels,
    /// The width of a comparison below which the number of hidden lines is left out (COMPARE-025).
    pub comparison_least_width_with_hidden_count: LogicalPixels,
    /// The width of a comparison below which the button "Summary" has no text, when nothing can be staged in it (COMPARE-022).
    pub comparison_least_width_with_summary_text: LogicalPixels,
    /// The width of a comparison below which its buttons have no texts, when something can be staged or unstaged in it (COMPARE-022).
    pub comparison_least_width_with_staging_texts: LogicalPixels,
    /// The height of the line with the names of the texts of a comparison (COMPARE-012).
    pub comparison_names_height: LogicalPixels,
    /// The space left of each of those names.
    pub comparison_names_inset: LogicalPixels,
    /// The room between the icon of a file and its name above a text of a comparison.
    pub comparison_name_icon_gap: LogicalPixels,
    /// The least width that the line between the texts of a comparison leaves each of them (COMPARE-044).
    pub comparison_smallest_side_width: LogicalPixels,
    /// The width of the outlining margin.
    pub editor_outlining_margin: LogicalPixels,
    /// The space between the outlining margin and the text.
    pub editor_text_inset: LogicalPixels,
    /// The height of the editor's bottom bar.
    pub editor_bottom_bar_height: LogicalPixels,
    /// The gap between the items of the editor's bottom bar (EDITOR-041).
    pub editor_bottom_bar_gap: LogicalPixels,
    /// The space left and right of the text in a boxed item of the editor's bottom bar (EDITOR-047, EDITOR-048).
    pub editor_bottom_bar_item_padding: LogicalPixels,
    /// The width of the bottom bar's zoom box.
    pub zoom_box_width: LogicalPixels,
    /// The length of a structure guide dash.
    pub editor_guide_dash: LogicalPixels,
    /// The gap between structure guide dashes.
    pub editor_guide_gap: LogicalPixels,
    /// The width and height of the dot that marks a space (INVISCHAR-001).
    pub editor_space_dot: LogicalPixels,
    /// How far the head of the arrow that marks a tab reaches to each side (INVISCHAR-001).
    pub editor_tab_arrow_head: LogicalPixels,
    /// The width of the caret.
    pub editor_caret_width: LogicalPixels,
    /// The thickness of the stroke of the wavy line under an error, a warning or a message, at 100% zoom (DIAG-022).
    pub editor_diagnostic_line_thickness: LogicalPixels,
    /// The thickness of the border of the box around the caret's line.
    pub editor_caret_line_border: LogicalPixels,
    /// The height of an editor line at 100% zoom (EDITOR-026).
    pub editor_line_height: LogicalPixels,
    /// The height of the line of a reference hint at 100% zoom, three quarters of an editor line (REFHINT-003).
    pub editor_reference_hint_height: LogicalPixels,
    /// The box with the list of references that a reference hint opens, with its border (REFHINT-053).
    pub reference_list_width: LogicalPixels,
    /// A row of that list.
    pub reference_list_row_height: LogicalPixels,
    /// The room between the border of the box and what is in it.
    pub reference_list_padding: LogicalPixels,
    /// The line below the rows, with Collapse All.
    pub reference_list_footer_height: LogicalPixels,
    /// How far left of the hint the box begins.
    pub reference_list_offset: LogicalPixels,
    /// How wide and high the glyph of a part in the line of a reference hint is, at 100% zoom (REFHINT-070).
    pub reference_hint_glyph_size: LogicalPixels,
    /// How far the pointer stands out of the box. It is twice as wide.
    pub reference_list_pointer_height: LogicalPixels,
    /// The distance between the end of a line of code and what stands behind it without being part of it, at 100% zoom (THEMEDARK-620).
    pub editor_line_note_gap: LogicalPixels,
    /// The distance between the end of a line of code and the icon of a note behind it, at 100% zoom (THEMEDARK-761).
    pub mark_note_gap: LogicalPixels,
    /// The height and the width of the tip with which the window of a note points at its icon (THEMEDARK-761).
    pub mark_note_tip_height: LogicalPixels,
    /// How far left of the icon the window of a note begins (THEMEDARK-761).
    pub mark_note_window_offset: LogicalPixels,
    /// The width of the exception window at first (THEMEDARK-760).
    pub exception_window_width: LogicalPixels,
    /// The smallest width of the exception window (THEMEDARK-760).
    pub exception_window_minimum_width: LogicalPixels,
    /// The smallest height of the exception window (THEMEDARK-760).
    pub exception_window_minimum_height: LogicalPixels,
    /// The room at the sides of what the exception window holds, and between its parts (THEMEDARK-760).
    pub exception_window_inset: LogicalPixels,
    /// The most height that the text of an exception takes before it scrolls, as long as the size of the window was not changed (THEMEDARK-762).
    pub exception_window_text_height: LogicalPixels,
    /// The width and the height of the corner by which the size of the exception window is changed (THEMEDARK-762).
    pub exception_window_corner: LogicalPixels,
    /// The width and the height of a check box in the exception window (THEMEDARK-762).
    pub exception_window_check_box: LogicalPixels,
    /// The space the line number margin keeps left of the numbers, beyond the digits themselves (EDITOR-004).
    pub editor_line_number_leading: LogicalPixels,
    /// The width of the editor's vertical scroll bar, which zoom does not change (EDITOR-036).
    pub editor_scroll_bar_width: LogicalPixels,
    /// The width of the vertical scroll bar's thumb (EDITOR-036).
    pub editor_scroll_thumb_width: LogicalPixels,
    /// How long the triangle of a scroll bar's arrow is, from its base to where it points (EDITOR-036, EDITOR-039).
    pub scroll_arrow_length: LogicalPixels,
    /// How broad its base is.
    pub scroll_arrow_breadth: LogicalPixels,
    /// The distance of the triangle from the end of the scroll bar, and from the track on its other side.
    pub scroll_arrow_inset: LogicalPixels,
    /// How far an arrow scrolls up or down what has no rows of one height (SCROLLBAR-010).
    pub scroll_arrow_row_step: LogicalPixels,
    /// How far an arrow scrolls to the side what has no columns of characters (SCROLLBAR-010).
    pub scroll_arrow_side_step: LogicalPixels,
    /// The height of the horizontal scroll bar's thumb in the bottom bar (EDITOR-039).
    pub editor_horizontal_thumb_height: LogicalPixels,
    /// The least room the horizontal scroll bar needs to stay in the bottom bar (EDITOR-039).
    pub editor_horizontal_scroll_bar_room: LogicalPixels,
    /// The height of the caret's mark in the vertical scroll bar (EDITOR-037).
    pub editor_scroll_caret_mark: LogicalPixels,
    /// How far a feature's mark in the vertical scroll bar, such as that of a match, is from the bar's left edge (specs/search/quick-find.md, Measurements).
    pub editor_scroll_mark_left: LogicalPixels,
    /// The width of such a mark.
    pub editor_scroll_mark_width: LogicalPixels,
    /// The height of such a mark.
    pub editor_scroll_mark_height: LogicalPixels,
    /// The width of the bar that says something about a line in the indicator margin (COVERAGE-020).
    pub editor_line_bar_width: LogicalPixels,
    /// The width of the mark of such a line in the vertical scroll bar, right of the change marks (COVERAGE-021).
    pub editor_line_bar_scroll_mark_width: LogicalPixels,
    /// The height of such a mark.
    pub editor_line_bar_scroll_mark_height: LogicalPixels,
    /// The most height the list that opens from an inheritance margin icon takes (INHERIT-010).
    pub inheritance_menu_max_height: LogicalPixels,
    /// The space above and below the rows of that list (INHERIT-010).
    pub inheritance_menu_padding: LogicalPixels,
    /// Where the icon of a heading row of that list starts, from the list's left border (INHERIT-011).
    pub inheritance_menu_heading_icon_left: LogicalPixels,
    /// Where the label of a heading row of that list starts, from the list's left border (INHERIT-011).
    pub inheritance_menu_heading_text_left: LogicalPixels,
    /// Where the symbol icon of a target row of that list starts, from the list's left border (INHERIT-011).
    pub inheritance_menu_target_icon_left: LogicalPixels,
    /// Where the label of a target row of that list starts, from the list's left border (INHERIT-011).
    pub inheritance_menu_target_text_left: LogicalPixels,
    /// The width the list keeps at its right for the scroll bar when it shows one (INHERIT-010).
    pub inheritance_menu_scroll_column: LogicalPixels,
    /// The width of the scroll bar's thumb of that list (INHERIT-010).
    pub inheritance_menu_scroll_width: LogicalPixels,
    /// How far the scroll bar's thumb is from the list's inner right edge (INHERIT-010).
    pub inheritance_menu_scroll_inset: LogicalPixels,
    /// The width of an arrow of that list's scroll bar (INHERIT-010).
    pub inheritance_menu_scroll_arrow_width: LogicalPixels,
    /// The height of an arrow of that list's scroll bar (INHERIT-010).
    pub inheritance_menu_scroll_arrow_height: LogicalPixels,
    /// The room after the longest row of that list (INHERIT-010).
    pub inheritance_menu_trailing_space: LogicalPixels,
    /// The height of a completion list row (COMPLETION-103).
    pub completion_row_height: LogicalPixels,
    /// The most height the completion list's rows take before it scrolls: 8½ rows (COMPLETION-103).
    pub completion_rows_max_height: LogicalPixels,
    /// The width of the completion list's border (COMPLETION-107).
    pub completion_border_width: LogicalPixels,
    /// The width of the completion list's icon column (COMPLETION-105).
    pub completion_icon_column_width: LogicalPixels,
    /// The size of a completion item's icon (COMPLETION-105, COMPLETION-120).
    pub completion_icon_size: LogicalPixels,
    /// The space between the start of a row's text area and the item's name (COMPLETION-105).
    pub completion_text_inset: LogicalPixels,
    /// The space between the caret's line box and a completion list opened below it (COMPLETION-102).
    pub completion_gap_below_line: LogicalPixels,
    /// The width of the completion list's scroll bar (COMPLETION-106).
    pub completion_scroll_bar_width: LogicalPixels,
    /// The width of the completion list's scroll bar thumb (COMPLETION-106).
    pub completion_scroll_thumb_width: LogicalPixels,
    /// The height of the completion list's filter bar, below its line (COMPLETION-160).
    pub completion_filter_bar_height: LogicalPixels,
    /// The size of a completion filter button (COMPLETION-160).
    pub completion_filter_button_size: LogicalPixels,
    /// The distance between the starts of neighbouring completion filter buttons (COMPLETION-160).
    pub completion_filter_button_pitch: LogicalPixels,
    /// The width of the separator after the expander button (COMPLETION-160).
    pub completion_expander_separator_width: LogicalPixels,
    /// The thickness of the line under suggestion mode's typed-text row (COMPLETION-081).
    pub completion_typed_text_line_width: LogicalPixels,
    /// The space between the description box's left border and its text (COMPLETION-142).
    pub completion_description_padding_left: LogicalPixels,
    /// The space between the description box's top border and its first line (COMPLETION-142).
    pub completion_description_padding_top: LogicalPixels,
    /// The space between the description box's text and its right border (COMPLETION-142).
    pub completion_description_padding_right: LogicalPixels,
    /// The distance between lines of the description box (COMPLETION-142).
    pub completion_description_line_height: LogicalPixels,
    /// The space between the left and right edges of the box about a symbol and its text (SYMINFO-021).
    pub symbol_information_text_inset: LogicalPixels,
    /// The space between the upper and lower edges of the box about a symbol and its lines (SYMINFO-021).
    pub symbol_information_line_inset: LogicalPixels,
    /// The distance between lines of the box about a symbol (SYMINFO-021).
    pub symbol_information_line_height: LogicalPixels,
    /// The gap before each further part in the box about a symbol (SYMINFO-012).
    pub symbol_information_section_gap: LogicalPixels,
    /// The width that the box about a symbol has at most (SYMINFO-022).
    pub symbol_information_maximum_width: LogicalPixels,
    /// The gap between the line of a name and the box about it (SYMINFO-020).
    pub symbol_information_line_gap: LogicalPixels,
    /// The gap between the caret's line and the box about the parameters of a call (PARAMINFO-005).
    pub parameter_info_line_gap: LogicalPixels,
    /// The distance between lines of the box about parameters (THEMEDARK-790).
    pub parameter_info_line_height: LogicalPixels,
    /// The space between the border of the box about parameters and its text at the left and the right (THEMEDARK-790).
    pub parameter_info_text_inset: LogicalPixels,
    /// How large the arrows before the signature are, which change the overload (THEMEDARK-790).
    pub parameter_info_arrow_size: LogicalPixels,
    /// The gap beside each of these arrows (THEMEDARK-790).
    pub parameter_info_arrow_gap: LogicalPixels,
    /// How thick the border of the box for a new name and that of its field are (THEMEDARK-600).
    pub rename_box_border_width: LogicalPixels,
    /// The space between that border and the rows, at the left, the right and above (THEMEDARK-600).
    pub rename_box_inset: LogicalPixels,
    /// The space below the last row (THEMEDARK-600).
    pub rename_box_bottom_inset: LogicalPixels,
    /// How high the field for the new name is (THEMEDARK-600).
    pub rename_box_field_height: LogicalPixels,
    /// How wide the field is at least (THEMEDARK-600).
    pub rename_box_field_minimum_width: LogicalPixels,
    /// The space between the border of the field and its text (THEMEDARK-600).
    pub rename_box_field_text_inset: LogicalPixels,
    /// How high each row of text below the field is (THEMEDARK-600).
    pub rename_box_row_height: LogicalPixels,
    /// The space above such a row (THEMEDARK-600).
    pub rename_box_row_gap: LogicalPixels,
    /// The space above the row about the keys (THEMEDARK-600).
    pub rename_box_keys_gap: LogicalPixels,
    /// How wide the place of the arrow behind the field is (THEMEDARK-600).
    pub rename_box_arrow_width: LogicalPixels,
    /// How wide and high a check box is (THEMEDARK-600).
    pub rename_box_check_box_size: LogicalPixels,
    /// The space between a check box and its label (THEMEDARK-600).
    pub rename_box_check_box_label_gap: LogicalPixels,
    /// How high the row of a check box is (THEMEDARK-600).
    pub rename_box_check_row_height: LogicalPixels,
    /// The space above the first of these rows (THEMEDARK-600).
    pub rename_box_check_rows_gap: LogicalPixels,
    /// The space between the last of these rows and the row about the keys (THEMEDARK-600).
    pub rename_box_check_rows_keys_gap: LogicalPixels,
    /// The size of the mark of a name that is not valid or taken (THEMEDARK-600).
    pub rename_box_mark_size: LogicalPixels,
    /// The space before and behind that mark (THEMEDARK-600).
    pub rename_box_mark_gap: LogicalPixels,
    /// The space between the line of the name and the box (THEMEDARK-600).
    pub rename_box_line_gap: LogicalPixels,
    /// The width of the question dialog, as long as its buttons and the longest row of its list fit (QUESTION-030).
    pub question_minimum_width: LogicalPixels,
    /// The width up to which the question dialog grows for its buttons and the longest row of its list (QUESTION-030).
    pub question_maximum_width: LogicalPixels,
    /// The size of a heading in the list of the question dialog that stands in large text (QUESTION-072).
    pub question_heading_size: LogicalPixels,
    /// The width of the buttons of a question dialog with a size of its own (QUESTION-072).
    pub question_wide_button_width: LogicalPixels,
    /// The space between these buttons (QUESTION-072).
    pub question_wide_button_gap: LogicalPixels,
    /// The width of the dialog that shows what a change of packages does (NUGET-034).
    pub packages_preview_width: LogicalPixels,
    /// The height of that dialog, its title bar included (NUGET-034).
    pub packages_preview_height: LogicalPixels,
    /// The width of the dialog that has the licenses of packages accepted (NUGET-033).
    pub packages_licenses_width: LogicalPixels,
    /// The height of that dialog, its title bar included (NUGET-033).
    pub packages_licenses_height: LogicalPixels,
    /// The width of the dialog that offers unsaved work after a crash (RECOVER-040).
    pub recovery_dialog_width: LogicalPixels,
    /// The width of the column with the names in that dialog's list (RECOVER-040).
    pub recovery_name_width: LogicalPixels,
    /// How narrow the column with the folders can become (RECOVER-048).
    pub recovery_folder_minimum_width: LogicalPixels,
    /// The width of the column with the times of the copies (RECOVER-040).
    pub recovery_time_width: LogicalPixels,
    /// The width of the column with the remarks (RECOVER-041).
    pub recovery_remark_width: LogicalPixels,
    /// The height of the title bar of a dialog (EDITOR-121).
    pub dialog_title_bar_height: LogicalPixels,
    /// The space between a dialog's left edge and its title.
    pub dialog_title_inset: LogicalPixels,
    /// The space between a dialog's left and right edges and its content: the question and the list box (EDITOR-121).
    pub dialog_content_inset: LogicalPixels,
    /// The space between the top of a dialog's body and the top of its question's line, which puts the capitals'
    /// tops 24 px below the title bar (EDITOR-121).
    pub dialog_question_top: LogicalPixels,
    /// The height of each line of a dialog's texts.
    pub dialog_question_line_height: LogicalPixels,
    /// The space between a dialog's question and the list box under it (EDITOR-121), and between the list box and the note
    /// under it (QUESTION-010).
    pub dialog_list_gap: LogicalPixels,
    /// The height of the question dialog's list box (EDITOR-121).
    pub question_list_height: LogicalPixels,
    /// The room at the left edge of a compared version for the sign of a line that differs (FILECMD-043).
    pub comparison_sign_width: LogicalPixels,
    /// The space between an item of the question dialog's list and the dimmer text after it (QUESTION-013).
    pub question_detail_gap: LogicalPixels,
    /// The space between a dialog list box's left border and its rows' text (EDITOR-121).
    pub dialog_list_text_inset: LogicalPixels,
    /// The space between a dialog's last text or list box and its buttons (EDITOR-121).
    pub dialog_button_top: LogicalPixels,
    /// The width of a dialog button whose label fits (EDITOR-121).
    pub dialog_button_width: LogicalPixels,
    /// The space on either side of the label of a dialog button that is wider for its label (QUESTION-030).
    pub dialog_button_padding: LogicalPixels,
    /// The height of a dialog button (EDITOR-121).
    pub dialog_button_height: LogicalPixels,
    /// The space between neighbouring dialog buttons (EDITOR-121).
    pub dialog_button_gap: LogicalPixels,
    /// The space between a dialog's buttons and its bottom edge (EDITOR-121).
    pub dialog_button_bottom: LogicalPixels,
    /// The height of a text box in a dialog, borders included (FILEOP-021).
    pub dialog_text_box_height: LogicalPixels,
    /// The space between the left border of a text box in a dialog and its text.
    pub dialog_text_box_text_inset: LogicalPixels,
    /// The height of the field in which the name of a tree row is edited, its frame included (FILEOP-070).
    pub tree_name_field_height: LogicalPixels,
    /// The space between the frame of that field and its text.
    pub tree_name_field_text_inset: LogicalPixels,
    /// The space between the end of the text of that field and its right frame, the caret included.
    pub tree_name_field_room: LogicalPixels,
    /// The width of the dialog that asks for a line number (GOTOLINE-002).
    pub go_to_line_dialog_width: LogicalPixels,
    /// The width of the dialog for a new item (FILEOP-021).
    pub new_item_dialog_width: LogicalPixels,
    /// The width at which the dialog Preview Changes opens (QUICKACT-011).
    pub previewed_changes_width: LogicalPixels,
    /// The height at which that dialog opens.
    pub previewed_changes_height: LogicalPixels,
    /// The width down to which that dialog can be made narrower.
    pub previewed_changes_minimum_width: LogicalPixels,
    /// The height down to which that dialog can be made lower.
    pub previewed_changes_minimum_height: LogicalPixels,
    /// The space between the parts of that dialog and its edges.
    pub previewed_changes_inset: LogicalPixels,
    /// The height of the tree with the changed places in that dialog.
    pub previewed_changes_tree_height: LogicalPixels,
    /// The width of the buttons of that dialog.
    pub previewed_changes_button_width: LogicalPixels,
    /// The height of the buttons of that dialog.
    pub previewed_changes_button_height: LogicalPixels,
    /// The space between those buttons.
    pub previewed_changes_button_gap: LogicalPixels,
    /// The width at which the page "Configure Startup Projects" opens (REFS-040).
    pub startup_page_width: LogicalPixels,
    /// The height at which that page opens.
    pub startup_page_height: LogicalPixels,
    /// The width down to which that page can be made narrower.
    pub startup_page_minimum_width: LogicalPixels,
    /// The height down to which that page can be made lower.
    pub startup_page_minimum_height: LogicalPixels,
    /// The width of the list of launch profiles in that page (REFS-042).
    pub startup_page_list_width: LogicalPixels,
    /// The height of a row in that list.
    pub startup_page_profile_height: LogicalPixels,
    /// The height of a row in the table of that page.
    pub startup_page_row_height: LogicalPixels,
    /// The width and the height of the buttons with icons in that page.
    pub startup_page_button_size: LogicalPixels,
    /// How far the parts of a choice stand to the right of its round button.
    pub startup_page_indent: LogicalPixels,
    /// The height of the search box of the page with the properties of a project (PROJPROP-002).
    pub project_properties_search_height: LogicalPixels,
    /// How far that box and the navigation stand from the edges of the page.
    pub project_properties_margin: LogicalPixels,
    /// The width of the navigation, right of which the settings begin.
    pub project_properties_navigation_width: LogicalPixels,
    /// The height of the row of a category in the navigation.
    pub project_properties_category_height: LogicalPixels,
    /// The height of the row of a section there.
    pub project_properties_section_height: LogicalPixels,
    /// How far the rows of sections are indented there.
    pub project_properties_section_indent: LogicalPixels,
    /// The height of the large heading of a category in the settings.
    pub project_properties_heading_height: LogicalPixels,
    /// How far right of the names of the sections the rows begin.
    pub project_properties_rows_start: LogicalPixels,
    /// About how high a row is, which stays in view when the settings are scrolled to their end.
    pub project_properties_row_height: LogicalPixels,
    /// The width of the lists and text boxes.
    pub project_properties_box_width: LogicalPixels,
    /// The height of a text box with one line.
    pub project_properties_text_box_height: LogicalPixels,
    /// The height of one with several.
    pub project_properties_several_lines_height: LogicalPixels,
    /// The height of a drop-down list.
    pub project_properties_list_height: LogicalPixels,
    /// The width at which descriptions wrap.
    pub project_properties_description_width: LogicalPixels,
    /// The width of the bar beside a row that the project file sets.
    pub project_properties_set_bar_width: LogicalPixels,
    /// The width of the bar beside what an expression comes to.
    pub project_properties_result_bar_width: LogicalPixels,
    /// The height of that bar.
    pub project_properties_result_height: LogicalPixels,
    /// How far the parts of a row stand from its bar.
    pub project_properties_box_indent: LogicalPixels,
    /// The gap between parts of a row that stand beside each other, and around those that stand below each other.
    pub project_properties_gap: LogicalPixels,
    /// The gap between parts of a row that stand below each other.
    pub project_properties_line_gap: LogicalPixels,
    /// The width and the height of the gear and of the question mark of a row.
    pub project_properties_gear_size: LogicalPixels,
    /// The width of the boxes for a new global using (PROJPROP-043).
    pub project_properties_new_using_width: LogicalPixels,
    /// The width of the box for the name of a global using in the table.
    pub project_properties_using_width: LogicalPixels,
    /// The width of the box for its alias.
    pub project_properties_using_alias_width: LogicalPixels,
    /// The gap between the columns of the table.
    pub project_properties_using_gap: LogicalPixels,
    /// The height of a line of the table.
    pub project_properties_using_row_height: LogicalPixels,
    /// The width at which the dialog for references to projects opens (REFS-001).
    pub reference_dialog_width: LogicalPixels,
    /// The height at which that dialog opens.
    pub reference_dialog_height: LogicalPixels,
    /// The width down to which that dialog can be made narrower.
    pub reference_dialog_minimum_width: LogicalPixels,
    /// The height down to which that dialog can be made lower.
    pub reference_dialog_minimum_height: LogicalPixels,
    /// The width of the part of that dialog beside the table, with the search box (REFS-002).
    pub reference_dialog_side_width: LogicalPixels,
    /// The space around the parts of that dialog and between them.
    pub reference_dialog_gap: LogicalPixels,
    /// The width of the buttons of that dialog.
    pub reference_dialog_button_width: LogicalPixels,
    /// The height of the buttons of that dialog.
    pub reference_dialog_button_height: LogicalPixels,
    /// The width of the column with the names in that dialog, before the user changes it.
    pub reference_name_width: LogicalPixels,
    /// The height of a row in the table of that dialog.
    pub reference_row_height: LogicalPixels,
    /// The width of the box of Go To All until the user changes it (GOTOALL-002).
    pub go_to_all_width: LogicalPixels,
    /// The height of the box of Go To All until the user changes it (GOTOALL-002).
    pub go_to_all_height: LogicalPixels,
    /// The smallest width of the box of Go To All.
    pub go_to_all_smallest_width: LogicalPixels,
    /// The smallest height of the box of Go To All.
    pub go_to_all_smallest_height: LogicalPixels,
    /// The distance of the text field of Go To All from the edges of the box (GOTOALL-002).
    pub go_to_all_inset: LogicalPixels,
    /// The height of the text field of Go To All (GOTOALL-002).
    pub go_to_all_field_height: LogicalPixels,
    /// The height of the row with the filters of Go To All (GOTOALL-006).
    pub go_to_all_filter_row_height: LogicalPixels,
    /// The height of a filter button of Go To All (GOTOALL-006).
    pub go_to_all_filter_height: LogicalPixels,
    /// The height of a row of Go To All (GOTOALL-011).
    pub go_to_all_row_height: LogicalPixels,
    /// The height of the preview of Go To All, with its heading (GOTOALL-013).
    pub go_to_all_preview_height: LogicalPixels,
    /// The height of the heading of the preview of Go To All (GOTOALL-013).
    pub go_to_all_preview_heading_height: LogicalPixels,
    /// The width of each button in the title bar of a dialog that is as large as a window of its own.
    pub wide_dialog_title_button_width: LogicalPixels,
    /// The width at which the dialog for new projects opens (specs/shell/new-project.md, Measurements).
    pub project_dialog_width: LogicalPixels,
    /// The height at which that dialog opens.
    pub project_dialog_height: LogicalPixels,
    /// The width down to which that dialog can be made narrower.
    pub project_dialog_minimum_width: LogicalPixels,
    /// The height down to which that dialog can be made lower.
    pub project_dialog_minimum_height: LogicalPixels,
    /// The space between the edges of that dialog and what is in it, and between its large parts.
    pub project_dialog_margin: LogicalPixels,
    /// The height of the line with the heading of that dialog.
    pub project_dialog_heading_height: LogicalPixels,
    /// The most that the part beside the list of the kinds is wide.
    pub project_dialog_side_width: LogicalPixels,
    /// The width of the box that searches the kinds.
    pub project_dialog_search_width: LogicalPixels,
    /// How far that box begins below the title bar.
    pub project_dialog_search_top: LogicalPixels,
    /// The width of each filter over the list of the kinds.
    pub project_dialog_filter_width: LogicalPixels,
    /// The space between the filters, and above and below them.
    pub project_dialog_filter_gap: LogicalPixels,
    /// The width of the buttons of that dialog.
    pub project_dialog_button_width: LogicalPixels,
    /// The height of the buttons of that dialog.
    pub project_dialog_button_height: LogicalPixels,
    /// The space between the buttons of that dialog.
    pub project_dialog_button_gap: LogicalPixels,
    /// The height of the line with the kind on its second page.
    pub project_dialog_subheading_height: LogicalPixels,
    /// The width of the boxes on its second and third page.
    pub project_dialog_box_width: LogicalPixels,
    /// The space between one of these boxes and the label above it, or the sentence below it.
    pub project_dialog_label_gap: LogicalPixels,
    /// The space between one of these boxes and the label of the next one.
    pub project_dialog_box_gap: LogicalPixels,
    /// The width of the button beside the box of the location.
    pub project_dialog_browse_width: LogicalPixels,
    /// The space between that button and the box.
    pub project_dialog_browse_gap: LogicalPixels,
    /// The width and the height of the picture of a kind of project (NEWPROJ-070).
    pub project_kind_picture_size: LogicalPixels,
    /// The height of a kind in the list when the description of each fits into one line.
    pub project_kind_row_height: LogicalPixels,
    /// The height of a kind in the list when some description needs two lines.
    pub project_kind_tall_row_height: LogicalPixels,
    /// The height of a kind in the list of those used last.
    pub project_used_kind_row_height: LogicalPixels,
    /// How far the picture of a kind stands from the left edge of its row.
    pub project_kind_picture_left: LogicalPixels,
    /// How far the texts of a kind begin behind the left edge of its row.
    pub project_kind_text_left: LogicalPixels,
    /// The space above and below what stands in the row of a kind.
    pub project_kind_row_inset: LogicalPixels,
    /// The height of a line of text in the row of a kind.
    pub project_kind_line_height: LogicalPixels,
    /// The height of a small label of a kind.
    pub project_kind_label_height: LogicalPixels,
    /// The space between two labels, and between them and the text above.
    pub project_kind_label_gap: LogicalPixels,
    /// The space at both sides of the text in a label.
    pub project_kind_label_padding: LogicalPixels,
    /// How round the corners of a label are.
    pub project_kind_label_rounding: LogicalPixels,
    /// The width of the dialog that asks for the name and e-mail address of commits (GITBASE-043).
    pub identity_dialog_width: LogicalPixels,
    /// The width of the dialog that says a push was refused (GITREMOTE-042).
    pub push_failed_dialog_width: LogicalPixels,
    /// The height of the dialog that says a push was refused (GITREMOTE-042).
    pub push_failed_dialog_height: LogicalPixels,
    /// The width of the Abort, Continue and Skip buttons of the Git Changes window (GITCONFLICT-003).
    pub git_operation_button_width: LogicalPixels,
    /// The height of the Abort, Continue and Skip buttons of the Git Changes window (GITCONFLICT-003).
    pub git_operation_button_height: LogicalPixels,
    /// The size of a round button in a dialog (GITBASE-043).
    pub dialog_radio_size: LogicalPixels,
    /// The width that the box for the name of a new item keeps however long the folder before it is (FILEOP-021).
    pub new_item_name_minimum_width: LogicalPixels,
    /// The space between the folder of a new item and the box for its name.
    pub new_item_folder_gap: LogicalPixels,
    /// The width of the edges of a dialog that resize it where the system has none of its own.
    pub dialog_resize_edge: LogicalPixels,
    /// The width of the lists under Undo and Redo, borders included (UNDOREDO-025).
    pub undo_list_width: LogicalPixels,
    /// Where the text of their rows starts, from the list's left border (UNDOREDO-025).
    pub undo_list_text_left: LogicalPixels,
    /// The height of their count line, without the line above it (UNDOREDO-025).
    pub undo_list_count_line_height: LogicalPixels,
    /// The width of the drop-down part of a toolbar split button, inside the button's border (MAINWIN-040).
    pub toolbar_drop_down_width: LogicalPixels,
    /// The space between the main toolbar's grip and its first button (MAINWIN-039).
    pub toolbar_grip_gap: LogicalPixels,
    /// The space between a separator of the main toolbar and the group after it (FILECMD-001).
    pub toolbar_group_gap: LogicalPixels,
    /// The smallest width of the bar at a breakpoint (THEMEDARK-610).
    pub breakpoint_bar_width: LogicalPixels,
    /// The height of the row with the links of that bar (THEMEDARK-610).
    pub breakpoint_bar_height: LogicalPixels,
    /// The height of each line of text below them (THEMEDARK-610).
    pub breakpoint_bar_line_height: LogicalPixels,
    /// The space between a toolbar button and its tooltip below it (MAINWIN-042).
    pub tooltip_gap: LogicalPixels,
    /// The height of a tooltip, border included (MAINWIN-042).
    pub tooltip_height: LogicalPixels,
    /// The height of each line of a tooltip with several lines, so that two lines make 40 px (STARTBAR-005).
    pub tooltip_line_height: LogicalPixels,
    /// The space between a tooltip's inner left and right edges and its text (MAINWIN-042).
    pub tooltip_text_inset: LogicalPixels,
    /// The width at which the text of a tooltip for cut-off text goes on in the next line (ERRORLIST-028).
    pub tooltip_wrap_width: LogicalPixels,
    /// A row of a list with columns (ERRORLIST-004).
    pub list_row_height: LogicalPixels,
    /// The headings of a list with columns, with the line below them.
    pub column_heading_height: LogicalPixels,
    /// The space between the sides of a cell or a heading and its text.
    pub list_cell_inset: LogicalPixels,
    /// The narrowest that a column gets when the user drags its edge (FINDFILES-074).
    pub column_minimum_width: LogicalPixels,
    /// How far beside the line between two headings the pointer still takes that line (FINDFILES-074).
    pub column_line_reach: LogicalPixels,
    /// How wide the mark is that shows where a dragged column lands (LISTCOL-003).
    pub column_landing_mark_width: LogicalPixels,
    /// How wide the triangle is that shows how a column is sorted (FINDFILES-090).
    pub column_sort_mark_width: LogicalPixels,
    /// How tall that triangle is (FINDFILES-090).
    pub column_sort_mark_height: LogicalPixels,
    /// How much further in the text of a row is for each level that it is below another one (FINDFILES-033).
    pub list_level_indent: LogicalPixels,
    /// The strip at the left of a list whose rows stand in groups, for the marks of the groups: the first heading and the text of the rows under a group begin
    /// behind it (THEMEDARK-336).
    pub list_group_indent: LogicalPixels,
    /// The space between the left edge of such a list and the box of a group's expander, which is as large as an icon (THEMEDARK-336).
    pub list_expander_left: LogicalPixels,
    /// The space between the left edge of such a list and the guide of the rows under a group (THEMEDARK-337).
    pub list_guide_left: LogicalPixels,
    /// How wide that guide is (THEMEDARK-337).
    pub list_guide_width: LogicalPixels,
    /// The space between the left edge of a list whose groups stand inside each other and the box of the expander of an outermost group, which is as large as
    /// an icon and has the name of the group directly behind it (THEMEDARK-482).
    pub list_nested_expander_left: LogicalPixels,
    /// How far the columns of such a list and their headings begin behind its left edge with one level of groups. Each level more adds
    /// [`Self::list_level_indent`] (THEMEDARK-482).
    pub list_nested_columns_left: LogicalPixels,
    /// The room before the icon of a row in a tree, in which the arrow that folds the row stands (TESTEXP-020).
    pub list_fold_slot_width: LogicalPixels,
    /// The space between the icon before a text and that text (TESTEXP-020).
    pub list_leading_icon_gap: LogicalPixels,
    /// The Test Explorer's column Duration (TESTEXP-021).
    pub test_explorer_duration_width: LogicalPixels,
    /// The Test Explorer's column Traits (TESTEXP-021).
    pub test_explorer_traits_width: LogicalPixels,
    /// The Test Explorer's column Error Message (TESTEXP-021).
    pub test_explorer_message_width: LogicalPixels,
    /// The search box of the Test Explorer's toolbar (TESTEXP-002).
    pub test_explorer_search_box_width: LogicalPixels,
    /// The height of the Test Explorer's status line (TESTEXP-004).
    pub test_explorer_status_height: LogicalPixels,
    /// The border between the Test Explorer's list and its details (TESTEXP-001).
    pub test_explorer_details_border: LogicalPixels,
    /// The list's part of the room that the Test Explorer's list and details have together, until the user drags the border between them (TESTEXP-006).
    pub test_explorer_list_fraction: f32,
    /// The width of the Test Explorer from which on its details stand beside the list, and not below it (TESTEXP-001).
    pub test_explorer_narrow_width: LogicalPixels,
    /// The space between the sides of the Test Explorer's details and what stands in them (TESTEXP-050).
    pub test_explorer_details_inset: LogicalPixels,
    /// The space between the check box and the text of a row in the list of a column's values (FINDFILES-086).
    pub value_filter_gap: LogicalPixels,
    /// The space between the sides of that list and what is in its rows (FINDFILES-086).
    pub value_filter_inset: LogicalPixels,
    /// How many values that list shows at most without scrolling (FINDFILES-086).
    pub value_filter_rows: usize,
    /// The space between the top of a list and the text shown in place of rows (ERRORLIST-005).
    pub list_message_top: LogicalPixels,
    /// The space between the left edge of a toolbar button with a text and its icon.
    pub toolbar_text_button_start: LogicalPixels,
    /// The space between its icon and its text.
    pub toolbar_text_button_gap: LogicalPixels,
    /// The space between its text and its right edge.
    pub toolbar_text_button_end: LogicalPixels,
    /// A drop-down box or a search box in a toolbar, with its border.
    pub toolbar_box_height: LogicalPixels,
    /// The width of that border, inside which the list of a drop-down box begins.
    pub toolbar_box_border: LogicalPixels,
    /// The space between the sides of such a box and its text.
    pub toolbar_box_text_inset: LogicalPixels,
    /// The width of the solution configuration box in the main toolbar (BUILDCONFIG-001).
    pub configuration_box_width: LogicalPixels,
    /// The width of the solution platform box in the main toolbar (BUILDCONFIG-001).
    pub platform_box_width: LogicalPixels,
    /// The space between neighbouring boxes of the debug toolbar (BUILDCONFIG-001, STARTBAR-001).
    pub debug_toolbar_box_gap: LogicalPixels,
    /// The height of a row of a list under a toolbar box (BUILDCONFIG-004, STARTBAR-031).
    pub toolbar_list_row_height: LogicalPixels,
    /// Where the text of a row in such a list starts, from the list's left border (BUILDCONFIG-004).
    pub toolbar_list_text_inset: LogicalPixels,
    /// The space after the widest text of such a list (BUILDCONFIG-004).
    pub toolbar_list_trailing_space: LogicalPixels,
    /// The longest that the startup item's label gets before it is cut off with "..." (STARTBAR edge cases).
    pub startup_item_label_maximum_width: LogicalPixels,
    /// The width of the Configuration Manager dialog (BUILDCONFIG-030).
    pub configuration_manager_width: LogicalPixels,
    /// The height of the Configuration Manager dialog (BUILDCONFIG-030).
    pub configuration_manager_height: LogicalPixels,
    /// The space between the edges of the configuration dialogs and their contents (BUILDCONFIG-030).
    pub configuration_dialog_inset: LogicalPixels,
    /// The space between a dialog's controls from top to bottom (BUILDCONFIG-030, BUILDCONFIG-040).
    pub configuration_dialog_gap: LogicalPixels,
    /// The width of a drop-down box in the Configuration Manager (BUILDCONFIG-030).
    pub configuration_manager_box_width: LogicalPixels,
    /// The height of the heading row of the Configuration Manager's grid (BUILDCONFIG-031).
    pub configuration_grid_heading_height: LogicalPixels,
    /// The height of a row of the Configuration Manager's grid (BUILDCONFIG-031).
    pub configuration_grid_row_height: LogicalPixels,
    /// The width of the grid's Project column (BUILDCONFIG-031).
    pub configuration_grid_project_width: LogicalPixels,
    /// The width of the grid's Configuration column (BUILDCONFIG-031).
    pub configuration_grid_configuration_width: LogicalPixels,
    /// The width of the grid's Platform column (BUILDCONFIG-031).
    pub configuration_grid_platform_width: LogicalPixels,
    /// The width of the grid's Build column (BUILDCONFIG-031).
    pub configuration_grid_build_width: LogicalPixels,
    /// The width of the grid's Deploy column (BUILDCONFIG-031).
    pub configuration_grid_deploy_width: LogicalPixels,
    /// The size of a check box in the Configuration Manager's grid (BUILDCONFIG-030).
    pub configuration_grid_check_box_size: LogicalPixels,
    /// The height of a drop-down box in a grid row (BUILDCONFIG-031).
    pub configuration_grid_box_height: LogicalPixels,
    /// The space between a label and the control under it in a configuration dialog (BUILDCONFIG-030).
    pub configuration_dialog_label_gap: LogicalPixels,
    /// The small space between rows of a configuration dialog (BUILDCONFIG-040).
    pub configuration_dialog_inner_gap: LogicalPixels,
    /// The space between the right edge of a configuration dialog's drop-down box and its arrow (BUILDCONFIG-030).
    pub configuration_dialog_arrow_inset: LogicalPixels,
    /// The padding around the check boxes of the Configuration Manager's grid (BUILDCONFIG-031).
    pub configuration_grid_check_cell_padding: LogicalPixels,
    /// The width of the New Solution Configuration dialog (BUILDCONFIG-040).
    pub new_configuration_dialog_width: LogicalPixels,
    /// The height of the New Solution Configuration dialog (BUILDCONFIG-040).
    pub new_configuration_dialog_height: LogicalPixels,
    /// The width of the New Solution Platform dialog (BUILDCONFIG-042).
    pub new_platform_dialog_width: LogicalPixels,
    /// The height of the New Solution Platform dialog (BUILDCONFIG-042).
    pub new_platform_dialog_height: LogicalPixels,
    /// The width of a text box in the New Solution Configuration dialog (BUILDCONFIG-040).
    pub new_configuration_box_width: LogicalPixels,
    /// The width of a text box in the New Solution Platform dialog (BUILDCONFIG-042).
    pub new_platform_box_width: LogicalPixels,
    /// The width of the Edit Configurations and Edit Platforms dialogs (BUILDCONFIG-044).
    pub edit_configurations_dialog_width: LogicalPixels,
    /// The height of the Edit Configurations and Edit Platforms dialogs (BUILDCONFIG-044).
    pub edit_configurations_dialog_height: LogicalPixels,
    /// The width of the list in an Edit Configurations or Edit Platforms dialog (BUILDCONFIG-044).
    pub edit_configurations_list_width: LogicalPixels,
    /// The height of the list in an Edit Configurations or Edit Platforms dialog (BUILDCONFIG-044).
    pub edit_configurations_list_height: LogicalPixels,
    /// The height of a row of that list (BUILDCONFIG-044).
    pub edit_configurations_row_height: LogicalPixels,
    /// The width of the Remove and Rename buttons of those dialogs (BUILDCONFIG-044).
    pub edit_configurations_button_width: LogicalPixels,
    /// The space between the Remove and Rename buttons (BUILDCONFIG-044).
    pub edit_configurations_button_gap: LogicalPixels,
    /// The width of the buttons of the configuration dialogs (BUILDCONFIG-030, BUILDCONFIG-040).
    pub configuration_dialog_button_width: LogicalPixels,
    /// The space between the buttons of the configuration dialogs (BUILDCONFIG-040).
    pub configuration_dialog_button_gap: LogicalPixels,
    /// The width down to which a search box in a toolbar shrinks (ERRORLIST-002).
    pub toolbar_search_box_minimum_width: LogicalPixels,
    /// The boxes for the scope and the source in the Error List's toolbar (ERRORLIST-002).
    pub error_list_box_width: LogicalPixels,
    /// The search box in the Error List's toolbar (ERRORLIST-002).
    pub error_list_search_box_width: LogicalPixels,
    /// The Error List's column with the glyph of the severity (ERRORLIST-003) and the triangle of the details before it (ERRORLIST-029).
    pub error_list_severity_width: LogicalPixels,
    /// The Error List's column Code.
    pub error_list_code_width: LogicalPixels,
    /// The Error List's column Project.
    pub error_list_project_width: LogicalPixels,
    /// The Error List's column File.
    pub error_list_file_width: LogicalPixels,
    /// The Error List's column Line.
    pub error_list_line_width: LogicalPixels,
    /// The Error List's column Path (ERRORLIST-018, as the ones below).
    pub error_list_path_width: LogicalPixels,
    /// The Error List's column Column.
    pub error_list_column_width: LogicalPixels,
    /// The Error List's columns Source and Tool.
    pub error_list_source_width: LogicalPixels,
    /// The bar in a cell of a list that shows a share (THEMEDARK-262, as the ones below).
    pub share_bar_width: LogicalPixels,
    /// How tall that bar is.
    pub share_bar_height: LogicalPixels,
    /// A row of the tables of the Code Coverage window.
    pub coverage_row_height: LogicalPixels,
    /// The Code Coverage window's columns with a number of lines or branches.
    pub coverage_number_width: LogicalPixels,
    /// Its columns with a share and the bar.
    pub coverage_share_width: LogicalPixels,
    /// The least width of its column with the names, and of those with a share.
    pub coverage_name_minimum_width: LogicalPixels,
    /// The box with the grouping above its table.
    pub coverage_grouping_box_width: LogicalPixels,
    /// The boxes to filter its tables by text.
    pub coverage_filter_box_width: LogicalPixels,
    /// The columns with the assembly and with one measure in its table of risk hotspots.
    pub coverage_measure_width: LogicalPixels,
    /// The column with the class in that table.
    pub coverage_class_width: LogicalPixels,
    /// The column with what is counted in its summary.
    pub coverage_summary_name_width: LogicalPixels,
    /// The box for the scope in the Task List's toolbar (THEMEDARK-480, as the ones below).
    pub task_list_scope_box_width: LogicalPixels,
    /// The search box in the Task List's toolbar.
    pub task_list_search_box_width: LogicalPixels,
    /// The Task List's column with the glyph of the priority.
    pub task_list_priority_width: LogicalPixels,
    /// The Task List's column Project.
    pub task_list_project_width: LogicalPixels,
    /// The Task List's column File.
    pub task_list_file_width: LogicalPixels,
    /// The Task List's column Line.
    pub task_list_line_width: LogicalPixels,
    /// The Task List's column Path.
    pub task_list_path_width: LogicalPixels,
    /// The Task List's column Column.
    pub task_list_column_width: LogicalPixels,
    /// The column Break When Thrown of Exception Settings (THEMEDARK-640, as the two below).
    pub exception_settings_break_width: LogicalPixels,
    /// Its column Conditions.
    pub exception_settings_conditions_width: LogicalPixels,
    /// Its column Additional Actions.
    pub exception_settings_actions_width: LogicalPixels,
    /// The search box in the toolbar of Exception Settings (THEMEDARK-642).
    pub exception_settings_search_box_width: LogicalPixels,
    /// The text box for the name of a type in Exception Settings (THEMEDARK-642).
    pub exception_settings_name_box_width: LogicalPixels,
    /// The column Name of the Bookmarks window (THEMEDARK-810, as the two below).
    pub bookmarks_name_width: LogicalPixels,
    /// Its column File.
    pub bookmarks_file_width: LogicalPixels,
    /// Its column Line.
    pub bookmarks_line_width: LogicalPixels,
    /// The column Name of the Breakpoints window (THEMEDARK-660, as the four below).
    pub breakpoints_name_width: LogicalPixels,
    /// Its column Labels.
    pub breakpoints_labels_width: LogicalPixels,
    /// Its column Condition.
    pub breakpoints_condition_width: LogicalPixels,
    /// Its column Hit Count.
    pub breakpoints_hit_count_width: LogicalPixels,
    /// Its column File.
    pub breakpoints_file_width: LogicalPixels,
    /// The search box in the toolbar of the Breakpoints window (THEMEDARK-661).
    pub breakpoints_search_box_width: LogicalPixels,
    /// The dialogs of the Breakpoints window (THEMEDARK-662).
    pub breakpoints_dialog_width: LogicalPixels,
    /// The width of the dialog for the labels of breakpoints (THEMEDARK-663).
    pub breakpoint_labels_dialog_width: LogicalPixels,
    /// The space around the content of that dialog.
    pub breakpoint_labels_inset: LogicalPixels,
    /// The height of the list in that dialog, its border included.
    pub breakpoint_labels_list_height: LogicalPixels,
    /// The width of the button that adds a label there.
    pub breakpoint_labels_add_width: LogicalPixels,
    /// The column of the Call Stack with the marks at the left of a row; Name has what is left (THEMEDARK-721, as the two below).
    pub call_stack_mark_width: LogicalPixels,
    /// Its column Language.
    pub call_stack_language_width: LogicalPixels,
    /// The search box in its toolbar.
    pub call_stack_search_box_width: LogicalPixels,
    /// The boxes Process and Thread on the second row of the toolbar (THEMEDARK-725).
    pub session_box_width: LogicalPixels,
    /// The box Stack Frame there (THEMEDARK-725).
    pub stack_frame_box_width: LogicalPixels,
    /// The column of the window Processes with the mark of the current program; Path has what the others leave (THEMEDARK-724, as the four below).
    pub processes_mark_width: LogicalPixels,
    /// Its column Name.
    pub processes_name_width: LogicalPixels,
    /// Its column ID.
    pub processes_id_width: LogicalPixels,
    /// Its column State.
    pub processes_state_width: LogicalPixels,
    /// Its columns Debugging and Connection.
    pub processes_kind_width: LogicalPixels,
    /// The space above the first row of the box Breakpoint Settings (THEMEDARK-680, as the six below).
    pub breakpoint_box_top: LogicalPixels,
    /// The space below its button.
    pub breakpoint_box_bottom: LogicalPixels,
    /// Its rows of the location, of a condition, of the message and of Continue code execution, and of what is wrong with one.
    pub breakpoint_box_row_height: LogicalPixels,
    /// Its row of Add condition.
    pub breakpoint_box_add_row_height: LogicalPixels,
    /// Its rows of the other check boxes.
    pub breakpoint_box_check_row_height: LogicalPixels,
    /// The space between its conditions and Actions.
    pub breakpoint_box_actions_top: LogicalPixels,
    /// The space above its button.
    pub breakpoint_box_button_top: LogicalPixels,
    /// The space between its left edge and its check boxes (THEMEDARK-681, as the seven below).
    pub breakpoint_box_inset: LogicalPixels,
    /// The space between its left edge and the lists of a condition.
    pub breakpoint_box_list_inset: LogicalPixels,
    /// The list of the kinds of conditions.
    pub breakpoint_box_kind_width: LogicalPixels,
    /// The list of the comparisons.
    pub breakpoint_box_comparison_width: LogicalPixels,
    /// The text box of a condition and that of the message, which are narrower when there is less room.
    pub breakpoint_box_text_width: LogicalPixels,
    /// The list of the breakpoints to wait for.
    pub breakpoint_box_awaited_width: LogicalPixels,
    /// The space between two controls of a row.
    pub breakpoint_box_gap: LogicalPixels,
    /// The space before the list of the breakpoints.
    pub breakpoint_box_awaited_gap: LogicalPixels,
    /// The width of its button Close (THEMEDARK-682).
    pub breakpoint_box_button_width: LogicalPixels,
    /// The height of that button (THEMEDARK-682).
    pub breakpoint_box_button_height: LogicalPixels,
    /// The column Name of the windows with variables; Type has what is left (THEMEDARK-700).
    pub variables_name_width: LogicalPixels,
    /// Their column Value.
    pub variables_value_width: LogicalPixels,
    /// The width of the dialog Quick Watch (THEMEDARK-703).
    pub quick_watch_width: LogicalPixels,
    /// Its height.
    pub quick_watch_height: LogicalPixels,
    /// The smallest width that the user can give it.
    pub quick_watch_minimum_width: LogicalPixels,
    /// The smallest height that the user can give it.
    pub quick_watch_minimum_height: LogicalPixels,
    /// The room between its content and its edges.
    pub quick_watch_inset: LogicalPixels,
    /// The width of its buttons.
    pub quick_watch_button_width: LogicalPixels,
    /// The height of its buttons.
    pub quick_watch_button_height: LogicalPixels,
    /// The room between buttons one below the other.
    pub quick_watch_button_gap: LogicalPixels,
    /// The room between the box with the expression and the buttons beside it.
    pub quick_watch_box_gap: LogicalPixels,
    /// The column Name of its list.
    pub quick_watch_name_width: LogicalPixels,
    /// The column Value of its list; Type has what is left.
    pub quick_watch_value_width: LogicalPixels,
    /// The search box in their toolbar (THEMEDARK-702).
    pub variables_search_box_width: LogicalPixels,
    /// The box with the depth of the search in their toolbar (THEMEDARK-702).
    pub variables_depth_box_width: LogicalPixels,
    /// The width and height of a check box in a row of a list with columns (THEMEDARK-641).
    pub list_check_box_size: LogicalPixels,
    /// The space between that box and the text behind it (THEMEDARK-641).
    pub list_check_box_gap: LogicalPixels,
    /// The height of a line of the Immediate window (THEMEDARK-780).
    pub immediate_line_height: LogicalPixels,
    /// The space between the left side of the Immediate window and the text (THEMEDARK-780).
    pub immediate_text_inset: LogicalPixels,
    /// The space between the left side of the Output window's text area and the text (OUTPUT-004).
    pub output_text_inset: LogicalPixels,
    /// The box with the outputs in the Output window's toolbar (OUTPUT-002).
    pub output_source_box_width: LogicalPixels,
    /// The width down to which that box shrinks (OUTPUT-002).
    pub output_source_box_minimum_width: LogicalPixels,
    /// The options window when it opens for the first time (OPTIONS-012).
    pub options_window_width: LogicalPixels,
    /// The height of the options window when it opens for the first time.
    pub options_window_height: LogicalPixels,
    /// The width down to which the options window can be made narrower.
    pub options_window_minimum_width: LogicalPixels,
    /// The height down to which the options window can be made lower.
    pub options_window_minimum_height: LogicalPixels,
    /// The space between the sides of the options window and what is in it (Measurements of the options window).
    pub options_window_edge: LogicalPixels,
    /// The space between the title bar of the options window and its search box.
    pub options_search_top: LogicalPixels,
    /// The space between the search box and the tree below it.
    pub options_tree_top: LogicalPixels,
    /// The tree and the search box of the options window.
    pub options_tree_width: LogicalPixels,
    /// A row of the tree in the options window (OPTIONS-020).
    pub options_tree_row_height: LogicalPixels,
    /// The indentation of each level of that tree.
    pub options_tree_indent: LogicalPixels,
    /// The space between the place of a row's chevron and its name in that tree.
    pub options_tree_name_gap: LogicalPixels,
    /// The space between the tree and the page.
    pub options_page_start: LogicalPixels,
    /// The space between the tree and the buttons below it.
    pub options_buttons_top: LogicalPixels,
    /// A button of the options window that needs no more for its label.
    pub options_button_width: LogicalPixels,
    /// The space between two buttons of the options window.
    pub options_button_gap: LogicalPixels,
    /// A line on a page of the options window: a check box with its label, and each line of a text.
    pub options_row_height: LogicalPixels,
    /// The space between a text, a group or a button on a page and what comes after it.
    pub options_item_gap: LogicalPixels,
    /// A check box on a page.
    pub options_check_box_size: LogicalPixels,
    /// The space between a check box and its label.
    pub options_check_box_label_gap: LogicalPixels,
    /// How much further in a setting stands that depends on the one above it.
    pub options_dependent_indent: LogicalPixels,
    /// The space between the sides of a group's frame and what is in it.
    pub options_group_inset: LogicalPixels,
    /// The space between the left side of a group's frame and its heading.
    pub options_group_heading_start: LogicalPixels,
    /// The space on either side of a group's heading in which its frame is not drawn (THEMEDARK-248).
    pub options_group_heading_padding: LogicalPixels,
    /// How thick the outline of the focused control on a page is, which is also the border of a box (THEMEDARK-245, THEMEDARK-248).
    pub options_control_outline: LogicalPixels,
    /// The grip in the lower right corner of the options window.
    pub options_grip_size: LogicalPixels,
    /// How tall a number box and a drop-down box on a page of the options window are (THEMEDARK-341).
    pub options_box_height: LogicalPixels,
    /// How wide a number box on a page is (THEMEDARK-341).
    pub options_number_box_width: LogicalPixels,
    /// How wide a number box with arrows on a page is, the arrows included (OPTENV-003).
    pub options_step_box_width: LogicalPixels,
    /// How wide the area of the two arrows in such a box is (OPTENV-003).
    pub options_step_width: LogicalPixels,
    /// How wide one of these arrows is.
    pub options_step_arrow_width: LogicalPixels,
    /// How tall one of these arrows is.
    pub options_step_arrow_height: LogicalPixels,
    /// The smallest width of a drop-down box on a page, which is wider when its longest entry needs more (THEMEDARK-341).
    pub options_choice_box_minimum_width: LogicalPixels,
    /// The space between the label of such a box, or the longest label of the rows around it, and the box (OPTENV-024).
    pub options_box_label_gap: LogicalPixels,
    /// The space between a row with such a box and the next row (OPTENV-024).
    pub options_box_row_gap: LogicalPixels,
    /// The height of a row with two lines in a list of the options window.
    pub options_list_row_height: LogicalPixels,
    /// The width and height of a button above a list of the options window.
    pub options_list_tool_size: LogicalPixels,
    /// The space between two buttons above a list of the options window.
    pub options_list_tool_gap: LogicalPixels,
    /// The space between the left border of the window "Find and Replace" and its controls (specs/search/find-in-files.md, as the ones below).
    pub find_window_left_inset: LogicalPixels,
    /// The space between the box with the search text and that with the new text in the window "Find and Replace".
    pub find_text_box_gap: LogicalPixels,
    /// The space between its controls and its right border.
    pub find_window_right_inset: LogicalPixels,
    /// The names of its pages, with the line under the chosen one.
    pub find_page_height: LogicalPixels,
    /// The box with the search text.
    pub find_text_box_height: LogicalPixels,
    /// The sides of a check box there.
    pub find_check_box_size: LogicalPixels,
    /// The distance from one check box to the next.
    pub find_check_box_pitch: LogicalPixels,
    /// How far a box with a label begins behind the beginning of its label.
    pub find_label_width: LogicalPixels,
    /// The width of the button "(a)+" beside a box of the window Find and Replace.
    pub find_expressions_button_width: LogicalPixels,
    /// The buttons, which are as wide as each other.
    pub find_button_width: LogicalPixels,
    /// The height of the buttons.
    pub find_button_height: LogicalPixels,
    /// The space between two buttons in a row.
    pub find_button_gap: LogicalPixels,
    /// The distance from one row of buttons to the next.
    pub find_button_pitch: LogicalPixels,
    /// The drop-down box in the toolbar of the results of Find in Files that filters the files.
    pub find_results_filter_box_width: LogicalPixels,
    /// The one there that groups the results.
    pub find_results_group_box_width: LogicalPixels,
    /// The search box there, where there is room.
    pub find_results_search_box_width: LogicalPixels,
    /// A row of the results of Find in Files.
    pub find_results_row_height: LogicalPixels,
    /// The column File of the results.
    pub find_results_file_width: LogicalPixels,
    /// The narrowest that the user can make it (FINDFILES-074).
    pub find_results_file_minimum_width: LogicalPixels,
    /// The columns Line and Col of the results.
    pub find_results_number_width: LogicalPixels,
    /// The column Path of the results.
    pub find_results_path_width: LogicalPixels,
    /// The column Extension of the results.
    pub find_results_extension_width: LogicalPixels,
    /// The search box in the toolbar of the results of Go To Implementation, where there is room (THEMEDARK-339).
    pub symbol_results_search_box_width: LogicalPixels,
    /// The column Project of those results (THEMEDARK-339).
    pub symbol_results_project_width: LogicalPixels,
    /// The width of the Kind column in the Find Symbol Results window (FINDREF-009).
    pub symbol_results_kind_width: LogicalPixels,
    /// How far below the pointer the box with the code around a result stands (FINDREF-011).
    pub symbol_results_box_gap: LogicalPixels,
    /// The box over the editor that finds text, with its borders: as narrow as it can be, which it is at first (specs/search/quick-find.md, as the ones
    /// below).
    pub find_box_width: LogicalPixels,
    /// The space above and below its rows, and between two options.
    pub find_box_gap: LogicalPixels,
    /// The line along its bottom edge that shows the focus. Its place stays without it.
    pub find_box_line_height: LogicalPixels,
    /// How far the search text begins from the left edge inside the box.
    pub find_box_text_left: LogicalPixels,
    /// The height of the search text.
    pub find_box_text_height: LogicalPixels,
    /// The space before its letters.
    pub find_box_text_inset: LogicalPixels,
    /// The room after the search text and the new text, for the buttons beside them.
    pub find_box_buttons_width: LogicalPixels,
    /// The space below the new text.
    pub find_box_new_text_gap: LogicalPixels,
    /// The height of the caret in it.
    pub find_box_caret_height: LogicalPixels,
    /// The room for the magnifier or the cross in it.
    pub find_box_text_button_width: LogicalPixels,
    /// The room for the arrow of a list at the right end of the search text, and of where to search.
    pub find_box_arrow_width: LogicalPixels,
    /// The sides of the button that switches to Replace.
    pub find_box_switch_size: LogicalPixels,
    /// The space before the button Find Next, and before where to search.
    pub find_box_button_gap: LogicalPixels,
    /// The small arrow beside Find Next.
    pub find_box_menu_button_width: LogicalPixels,
    /// The sides of the button of an option, and the height of where to search.
    pub find_box_option_size: LogicalPixels,
    /// The width of the button "(a)+" behind the options.
    pub find_box_expressions_width: LogicalPixels,
    /// The space between where to search and the right edge inside the box.
    pub find_box_place_right: LogicalPixels,
    /// The space before the letters of where to search and of the rows in its list.
    pub find_box_place_inset: LogicalPixels,
    /// The sides of the triangle of dots in the lower left corner.
    pub find_box_grip_size: LogicalPixels,
    /// The sides of the area there that takes the mouse.
    pub find_box_grip_area: LogicalPixels,
    /// How much narrower than the search text its list is.
    pub find_box_text_list_difference: LogicalPixels,
    /// A row in that list.
    pub find_box_text_row_height: LogicalPixels,
    /// A row in the list of places.
    pub find_box_place_row_height: LogicalPixels,
    /// The narrowest the content of the Git Changes window gets before it is cut at the right (GITCHANGES-005).
    pub git_changes_minimum_width: LogicalPixels,
    /// The space between the Git Changes window's sides and its boxes (GITCHANGES-020).
    pub git_changes_side_inset: LogicalPixels,
    /// The space above the first control of the Git Changes window (GITCHANGES-003).
    pub git_changes_top_inset: LogicalPixels,
    /// The space below the last section of the Git Changes window (GITCHANGES-004).
    pub git_changes_bottom_inset: LogicalPixels,
    /// The 1 px lines and borders of the Git Changes window (GITCHANGES-045).
    pub git_changes_border: LogicalPixels,
    /// The height of the box with the branch's name (GITCHANGES-020).
    pub git_changes_branch_box_height: LogicalPixels,
    /// The width of the arrow part of the branch box, behind its divider (GITCHANGES-020).
    pub git_changes_branch_box_arrow_width: LogicalPixels,
    /// How far the branch's name begins from the box's left edge (GITCHANGES-020).
    pub git_changes_branch_box_text_inset: LogicalPixels,
    /// How far the branch's name ends before the arrow part of the box (GITCHANGES-020).
    pub git_changes_branch_box_text_right_inset: LogicalPixels,
    /// The space between the branch box and the buttons beside it (GITCHANGES-003).
    pub git_changes_branch_buttons_gap: LogicalPixels,
    /// The height of the line with the outgoing and incoming commits (GITCHANGES-022).
    pub git_changes_commits_line_height: LogicalPixels,
    /// The space between what lies above the line with the commits and that line (GITCHANGES-003).
    pub git_changes_commits_gap: LogicalPixels,
    /// The space between the glyph of the commits line and its text (GITCHANGES-022).
    pub git_changes_commits_icon_gap: LogicalPixels,
    /// The height of the text area of the message box, without its strip (GITCHANGES-030).
    pub git_changes_message_text_height: LogicalPixels,
    /// The height of the strip below the message text, with the "#" button (GITCHANGES-030).
    pub git_changes_message_strip_height: LogicalPixels,
    /// How far the message text begins from the box's left border (GITCHANGES-030).
    pub git_changes_message_text_inset_left: LogicalPixels,
    /// How far the message text begins below the box's top border (GITCHANGES-030).
    pub git_changes_message_text_inset_top: LogicalPixels,
    /// The sides of the "#" button in the strip of the message box (GITCHANGES-008).
    pub git_changes_message_issue_size: LogicalPixels,
    /// How far the "#" button ends before the message box's right border (GITCHANGES-030).
    pub git_changes_message_issue_right: LogicalPixels,
    /// The space between the message box and the Commit button (GITCHANGES-034).
    pub git_changes_commit_gap: LogicalPixels,
    /// The height of the Commit button, and of the buttons beside the branch box (GITCHANGES-034).
    pub git_changes_commit_button_height: LogicalPixels,
    /// The width of the arrow part of the Commit button, behind its divider (GITCHANGES-034).
    pub git_changes_commit_button_arrow_width: LogicalPixels,
    /// The space before and after the Commit button's label (GITCHANGES-034).
    pub git_changes_commit_button_padding: LogicalPixels,
    /// The space between the Commit button and the Amend check box (GITCHANGES-034, GITCHANGES-070).
    pub git_changes_amend_gap: LogicalPixels,
    /// The sides of the Amend check box (GITCHANGES-070).
    pub git_changes_amend_box: LogicalPixels,
    /// The space between the Amend check box and its label (GITCHANGES-070).
    pub git_changes_amend_label_gap: LogicalPixels,
    /// The space between the Commit row and the first section header (GITCHANGES-003).
    pub git_changes_sections_gap: LogicalPixels,
    /// The height of a section's header (GITCHANGES-006).
    pub git_changes_section_header_height: LogicalPixels,
    /// The width of the chevron slot of a section's header (GITCHANGES-006).
    pub git_changes_section_header_chevron: LogicalPixels,
    /// The space between a section header's chevron and its name (GITCHANGES-006).
    pub git_changes_section_header_text_gap: LogicalPixels,
    /// The sides of a button at the right end of a section's header (GITCHANGES-007).
    pub git_changes_section_header_button: LogicalPixels,
    /// How far the buttons of a section header end before the window's right border (GITCHANGES-006).
    pub git_changes_section_header_right_inset: LogicalPixels,
    /// The space between a section header and its tree or its empty text (GITCHANGES-045).
    pub git_changes_tree_gap: LogicalPixels,
    /// The height of a row in the trees of the Git Changes window (GITCHANGES-045).
    pub git_changes_tree_row_height: LogicalPixels,
    /// The indentation of each level in the trees of the Git Changes window (GITCHANGES-045).
    pub git_changes_tree_indent: LogicalPixels,
    /// The space between a section with a tree and the header below it (GITCHANGES-003).
    pub git_changes_section_spacing: LogicalPixels,
    /// The height of the line that says that a section has nothing (GITCHANGES-012).
    pub git_changes_empty_section_height: LogicalPixels,
    /// How many rows a tree keeps when several trees share the room, if it has that many (GITCHANGES-004).
    pub git_changes_min_tree_rows: usize,
    /// The space around and between the parts of the message bar (GITBASE-034).
    pub git_changes_message_bar_padding: LogicalPixels,
    /// The space between the glyph, text and links of the message bar (GITBASE-034).
    pub git_changes_message_bar_gap: LogicalPixels,
    /// The height of the filter box of a section (GITCHANGES-082).
    pub git_changes_filter_height: LogicalPixels,
    /// The space between a section's header and its filter box (GITCHANGES-082).
    pub git_changes_filter_gap: LogicalPixels,
    /// How far the text of a filter box begins from its left border (GITCHANGES-082).
    pub git_changes_filter_text_inset: LogicalPixels,
    /// The sides of the magnifier at the right end of a filter box (GITCHANGES-082).
    pub git_changes_filter_glyph_size: LogicalPixels,
    /// How far the magnifier of a filter box ends before its right border (GITCHANGES-082).
    pub git_changes_filter_glyph_right: LogicalPixels,
    /// The space between the text of a filter box and its magnifier (GITCHANGES-082).
    pub git_changes_filter_text_glyph_gap: LogicalPixels,
    /// How far the Path column begins after the start of the Name column of the list view (GITCHANGES-081).
    pub git_changes_list_path_offset: LogicalPixels,
    /// The space between the Amend label and the short id of its commit (GITCHANGES-071).
    pub git_changes_amend_commit_gap: LogicalPixels,
    /// The width of the repository picker above the status bar (GITBAR-013), as wide as the branch picker there (GITBRANCH-001).
    pub git_repository_picker_width: LogicalPixels,
    /// The tallest the repository picker above the status bar gets before its rows scroll (GITBAR-013), as tall as the branch picker there (GITBRANCH-001).
    pub git_repository_picker_maximum_height: LogicalPixels,
    /// The space between the repository picker's sides and its rows, and between the parts of a row (GITBAR-013).
    pub git_repository_picker_spacing: LogicalPixels,
    /// The size of the first line of a stash's message in the stash details window (GITSTASH-026).
    pub git_stash_title_size: LogicalPixels,
    /// The width of the branch picker that hangs under the branch box, borders included (GITBRANCH-001).
    pub git_branch_picker_width: LogicalPixels,
    /// The height of the branch picker that hangs under the branch box, borders included (GITBRANCH-001).
    pub git_branch_picker_height: LogicalPixels,
    /// The width of the branch picker above the status bar (GITBAR-011).
    pub git_branch_picker_status_width: LogicalPixels,
    /// The height of the branch picker above the status bar (GITBAR-011).
    pub git_branch_picker_status_height: LogicalPixels,
    /// The space between the branch picker's left border and its content (GITBRANCH-002).
    pub git_branch_picker_side_inset: LogicalPixels,
    /// The space between the branch picker's right border and its content (GITBRANCH-002).
    pub git_branch_picker_right_inset: LogicalPixels,
    /// The height of the filter box of the branch picker (GITBRANCH-002).
    pub git_branch_picker_filter_height: LogicalPixels,
    /// How far the text of the filter box of the branch picker begins from its left border (GITBRANCH-002).
    pub git_branch_picker_filter_text_inset: LogicalPixels,
    /// The space between the filter box and the New Branch button (GITBRANCH-002).
    pub git_branch_picker_filter_button_gap: LogicalPixels,
    /// The width of the New Branch button (GITBRANCH-002).
    pub git_branch_picker_new_branch_width: LogicalPixels,
    /// The height of the New Branch button (GITBRANCH-002).
    pub git_branch_picker_new_branch_height: LogicalPixels,
    /// The space between the New Branch button and the "..." button (GITBRANCH-002).
    pub git_branch_picker_button_gap: LogicalPixels,
    /// The width of the "..." button (GITBRANCH-002).
    pub git_branch_picker_more_width: LogicalPixels,
    /// The height of the tabs of the branch picker, from the filter row to the line above the list (GITBRANCH-002).
    pub git_branch_picker_tabs_height: LogicalPixels,
    /// How far the first tab begins from the branch picker's left border (GITBRANCH-002).
    pub git_branch_picker_tabs_left: LogicalPixels,
    /// How far the second tab begins from the branch picker's left border (GITBRANCH-002).
    pub git_branch_picker_second_tab_left: LogicalPixels,
    /// The height of the line under the selected tab (GITBRANCH-002).
    pub git_branch_picker_tab_line_height: LogicalPixels,
    /// The height of the line across the branch picker above the list (GITBRANCH-002).
    pub git_branch_picker_list_line_height: LogicalPixels,
    /// The height of a row of the branch picker (GITBRANCH-004).
    pub git_branch_picker_row_height: LogicalPixels,
    /// How far the glyph of a row of the branch picker begins from the picker's left border (GITBRANCH-004).
    pub git_branch_picker_row_glyph_left: LogicalPixels,
    /// How far the highlighted row of the branch picker begins inside its border (GITBRANCH-007).
    pub git_branch_picker_row_highlight_left: LogicalPixels,
    /// How far the highlighted row of the branch picker ends inside its border, leaving room for the scroll bar (GITBRANCH-007).
    pub git_branch_picker_row_highlight_right: LogicalPixels,
    /// The space between the glyph of a row and its name (GITBRANCH-004).
    pub git_branch_picker_row_glyph_gap: LogicalPixels,
    /// The space between the right end of a row's name and the highlighted row's right border (GITBRANCH-006).
    pub git_branch_picker_row_text_right_inset: LogicalPixels,
    /// The sides of the badge on the branch glyph of a remote branch (GITBRANCH-004).
    pub git_branch_picker_badge_size: LogicalPixels,
    /// The width of the marks of the blue badge (GITBRANCH-004).
    pub git_branch_picker_badge_mark: LogicalPixels,
    /// How far a message in place of the rows begins from the picker's left border (GITBRANCH-008).
    pub git_branch_picker_empty_inset: LogicalPixels,
    /// The width of the dialog to create a branch (GITBRANCH-040).
    pub git_branch_create_dialog_width: LogicalPixels,
    /// The height of the dialog to create a branch (GITBRANCH-040).
    pub git_branch_create_dialog_height: LogicalPixels,
    /// The width of the dialog to rename a branch (GITBRANCH-050).
    pub git_branch_rename_dialog_width: LogicalPixels,
    /// The height of the dialog to rename a branch (GITBRANCH-050).
    pub git_branch_rename_dialog_height: LogicalPixels,
    /// The space above the content of a branch dialog (GITBRANCH-040).
    pub git_branch_dialog_top_inset: LogicalPixels,
    /// The space below the buttons of a branch dialog (GITBRANCH-040).
    pub git_branch_dialog_bottom_inset: LogicalPixels,
    /// The space between the parts of a branch dialog (GITBRANCH-040).
    pub git_branch_dialog_gap: LogicalPixels,
    /// The height of a label or a message line of a branch dialog (GITBRANCH-040).
    pub git_branch_dialog_line_height: LogicalPixels,
    /// The space between a check box and its label in a branch dialog (GITBRANCH-040).
    pub git_branch_dialog_check_box_gap: LogicalPixels,
    /// The space between the two check box rows of the dialog to create a branch (GITBRANCH-040).
    pub git_branch_dialog_check_box_gap_y: LogicalPixels,
    /// The tallest the list of the Based on drop-down gets (GITBRANCH-040).
    pub git_branch_dialog_base_list_max_height: LogicalPixels,
    /// The shortest the list of the Based on drop-down gets where there is room (GITBRANCH-040).
    pub git_branch_dialog_base_list_min_height: LogicalPixels,
    /// How wide the branches part of the Git Repository window is (GITHISTORY-003).
    pub git_history_left_width: LogicalPixels,
    /// How wide the divider between the parts of the Git Repository window is (GITHISTORY-003).
    pub git_history_divider_width: LogicalPixels,
    /// How wide the branches part of the Git Repository window is while it is collapsed (GITHISTORY-003).
    pub git_history_collapsed_width: LogicalPixels,
    /// How wide the branch filter box is (GITHISTORY-010).
    pub git_history_branch_filter_width: LogicalPixels,
    /// How tall a box of the Git Repository window is, such as the branch filter box (GITHISTORY-010).
    pub git_history_box_height: LogicalPixels,
    /// How far the branch filter box stands from the part's edge (GITHISTORY-010).
    pub git_history_left_inset: LogicalPixels,
    /// How far the tree box's left border stands from the part's edge (GITHISTORY-011).
    pub git_history_tree_left: LogicalPixels,
    /// How wide the tree box is (GITHISTORY-011).
    pub git_history_tree_width: LogicalPixels,
    /// How tall a row of the branch tree is (GITHISTORY-011).
    pub git_history_row_height: LogicalPixels,
    /// How far each level of the branch tree is indented (GITHISTORY-011).
    pub git_history_indent: LogicalPixels,
    /// How tall the toolbar of the Git Repository window is (GITHISTORY-020).
    pub git_history_toolbar_height: LogicalPixels,
    /// How tall the separators of that toolbar are (GITHISTORY-020).
    pub git_history_toolbar_separator_height: LogicalPixels,
    /// How large a toggled button of that toolbar is (GITHISTORY-020).
    pub git_history_toolbar_button: LogicalPixels,
    /// How far a toggled button of that toolbar stands below the well's line (GITHISTORY-020).
    pub git_history_toolbar_button_top: LogicalPixels,
    /// How wide the Filter History box is (GITHISTORY-020).
    pub git_history_filter_width: LogicalPixels,
    /// How tall the Filter History box is (GITHISTORY-020).
    pub git_history_filter_height: LogicalPixels,
    /// How far the line with the branches and tags stands below the well's line (GITHISTORY-021).
    pub git_history_names_top: LogicalPixels,
    /// How far the 2 px line below the names line stands below it (GITHISTORY-021).
    pub git_history_names_underline_gap: LogicalPixels,
    /// How thick the line below the names line is (GITHISTORY-021).
    pub git_history_names_line: LogicalPixels,
    /// How tall the row of column headings of the history is (GITHISTORY-030).
    pub git_history_headings_height: LogicalPixels,
    /// How tall a band of the history is (GITHISTORY-031).
    pub git_history_band_height: LogicalPixels,
    /// How much space stands between the bands of the history (GITHISTORY-031).
    pub git_history_band_gap: LogicalPixels,
    /// How far a column of the history stands after the ones before it: the labels column (GITHISTORY-030).
    pub git_history_labels_offset: LogicalPixels,
    /// How wide the graph column starts (GITHISTORY-030).
    pub git_history_graph_width: LogicalPixels,
    /// How wide the outgoing arrow column is (GITHISTORY-030).
    pub git_history_arrow_width: LogicalPixels,
    /// How wide the author column is (GITHISTORY-030).
    pub git_history_author_width: LogicalPixels,
    /// How wide the date column is (GITHISTORY-030).
    pub git_history_date_width: LogicalPixels,
    /// How wide the id column is (GITHISTORY-030).
    pub git_history_id_width: LogicalPixels,
    /// How far a history row stands from the left edge of the history (GITHISTORY-032).
    pub git_history_row_inset: LogicalPixels,
    /// How thick a line of the history graph is (GITHISTORY-034).
    pub git_history_graph_line: LogicalPixels,
    /// How large the ring of a commit in the history graph is (GITHISTORY-034).
    pub git_history_graph_ring: LogicalPixels,
    /// How large the filled disc of a merge or of the selected commit in the history graph is (GITHISTORY-034).
    pub git_history_graph_disc: LogicalPixels,
    /// How far apart two lanes of the history graph stand (GITHISTORY-034).
    pub git_history_graph_lane: LogicalPixels,
    /// How tall a label in the history is (GITHISTORY-033).
    pub git_history_label_height: LogicalPixels,
    /// How far the corners of a label in the history are rounded (GITHISTORY-033).
    pub git_history_label_radius: LogicalPixels,
    /// How large the author's picture in the history is (GITHISTORY-035).
    pub git_history_author_picture: LogicalPixels,
    /// How wide the commit details part of the Git Repository window is (GITHISTORY-050).
    pub git_history_details_width: LogicalPixels,
    /// How tall the title row of the commit details is (GITHISTORY-050).
    pub git_history_details_header_height: LogicalPixels,
    /// How far the content of the commit details stands from its edges (GITHISTORY-050).
    pub git_history_details_inset: LogicalPixels,
    /// The gap between the buttons of the Git Repository window's toolbar (GITHISTORY-020).
    pub git_history_toolbar_gap: LogicalPixels,
    /// The smallest gap in the Git Repository window, such as between labels (GITHISTORY-033).
    pub git_history_gap_tight: LogicalPixels,
    /// A small gap or padding in the Git Repository window (GITHISTORY-031).
    pub git_history_gap_small: LogicalPixels,
    /// A middle gap in the Git Repository window, such as between a glyph and its text (GITHISTORY-020).
    pub git_history_gap_medium: LogicalPixels,
    /// A larger gap in the Git Repository window, such as in the details' ID row (GITHISTORY-050).
    pub git_history_gap_large: LogicalPixels,
    /// The padding inside a label of the history and the inset of its outgoing arrow (GITHISTORY-032, GITHISTORY-033).
    pub git_history_label_pad: LogicalPixels,
    /// The width and height of the filter box's glyphs in the history's toolbar (GITHISTORY-020).
    pub git_history_filter_icon_box: LogicalPixels,
    /// How far the cross or magnifier stands from the right edge of the Filter History box (GITHISTORY-022).
    pub git_history_filter_icon_right: LogicalPixels,
    /// How much room the Filter History box leaves at the right for its glyphs (GITHISTORY-020).
    pub git_history_filter_text_right: LogicalPixels,
    /// How wide the labels column of a commit row is (GITHISTORY-032).
    pub git_history_labels_width: LogicalPixels,
    /// The least height of the message box of the commit details (GITHISTORY-050).
    pub git_history_message_min_height: LogicalPixels,
    /// The greatest height of the message box of the commit details; a longer message scrolls inside it (GITHISTORY-050).
    pub git_history_message_max_height: LogicalPixels,
    /// The least height of the message box while the message is edited (GITHISTORY-051).
    pub git_history_message_edit_min_height: LogicalPixels,
    /// How narrow the branches part of the Git Repository window can be dragged (GITHISTORY-003).
    pub git_history_min_left_width: LogicalPixels,
    /// How wide the branches part of the Git Repository window can be dragged (GITHISTORY-003).
    pub git_history_max_left_width: LogicalPixels,
    /// How far the outgoing arrow stands from the top and bottom of its box (GITHISTORY-032).
    pub git_history_arrow_inset: LogicalPixels,
    /// Half the width of the outgoing arrow's head (GITHISTORY-032).
    pub git_history_arrow_half: LogicalPixels,
    /// The height of the outgoing arrow's head (GITHISTORY-032).
    pub git_history_arrow_head: LogicalPixels,
    /// The thickness of the lines of the outgoing arrow (GITHISTORY-032).
    pub git_history_arrow_stroke: LogicalPixels,
    /// The height of the navigation bar (DOCWELL-020).
    pub navigation_bar_height: LogicalPixels,
    /// The height of a closed navigation bar box (DOCWELL-020).
    pub navigation_box_height: LogicalPixels,
    /// The height of an open or focused navigation bar box, with its border (DOCWELL-043).
    pub navigation_box_open_height: LogicalPixels,
    /// The inset of the bar's background at its left side (DOCWELL-020).
    pub navigation_bar_left_inset: LogicalPixels,
    /// The inset of the bar's background above its closed boxes (DOCWELL-020).
    pub navigation_bar_top_inset: LogicalPixels,
    /// The gap between two navigation bar boxes (DOCWELL-020).
    pub navigation_box_gap: LogicalPixels,
    /// The gap between the third box and the split button (DOCWELL-020).
    pub navigation_split_gap: LogicalPixels,
    /// The width of the split button at the right end of the bar (DOCWELL-020).
    pub navigation_split_button_width: LogicalPixels,
    /// The gap between the third box and the scroll bar's column, which has the split button's place while the editor is split (SPLIT-009).
    pub navigation_split_scroll_bar_gap: LogicalPixels,
    /// How far a navigation box's icon square stands from its left edge (DOCWELL-042).
    pub navigation_box_icon_left: LogicalPixels,
    /// How far a navigation box's text stands from its left edge (DOCWELL-042).
    pub navigation_box_text_left: LogicalPixels,
    /// How far a navigation box's arrow stands from its right edge (DOCWELL-042).
    pub navigation_box_arrow_right: LogicalPixels,
    /// The width of a navigation box's arrow (DOCWELL-042).
    pub navigation_box_arrow_width: LogicalPixels,
    /// The height of a navigation box's arrow (DOCWELL-042).
    pub navigation_box_arrow_height: LogicalPixels,
    /// The width of a navigation list's border (DOCWELL-045).
    pub navigation_list_border_width: LogicalPixels,
    /// The space between a navigation list's border and its rows (DOCWELL-045).
    pub navigation_list_padding: LogicalPixels,
    /// The height of a navigation list row (DOCWELL-045).
    pub navigation_list_row_height: LogicalPixels,
    /// The height of a navigation list at most, past which it scrolls (DOCWELL-046).
    pub navigation_list_max_height: LogicalPixels,
    /// How far a navigation list row's icon square stands from the list's left border (DOCWELL-045).
    pub navigation_list_icon_left: LogicalPixels,
    /// How far a navigation list row's text stands from the list's left border (DOCWELL-045).
    pub navigation_list_text_left: LogicalPixels,
    /// The room after a navigation list row's text that goes into the list's width (DOCWELL-045).
    pub navigation_list_trailing_space: LogicalPixels,
    /// The width of a navigation list's scroll bar (DOCWELL-046).
    pub navigation_list_scroll_bar_width: LogicalPixels,
    /// The width of a navigation list scroll bar's thumb (DOCWELL-046).
    pub navigation_list_scroll_thumb_width: LogicalPixels,
    /// The shortest a navigation list scroll bar's thumb gets (DOCWELL-046).
    pub navigation_list_scroll_min_thumb: LogicalPixels,
    /// The width of a navigation list scroll bar's arrows (DOCWELL-046).
    pub navigation_list_scroll_arrow_width: LogicalPixels,
    /// The height of a navigation list scroll bar's arrows (DOCWELL-046).
    pub navigation_list_scroll_arrow_height: LogicalPixels,
    /// How far a navigation list scroll bar's arrows stand from its top and bottom (DOCWELL-046).
    pub navigation_list_scroll_arrow_inset: LogicalPixels,
    /// How thick the lines are that close an embedded editor at the top and at the bottom (THEMEDARK-401).
    pub embedded_editor_frame: LogicalPixels,
    /// How thick the line below the sticky lines at the top of an editor is (THEMEDARK-560).
    pub sticky_lines_border: LogicalPixels,
    /// How high the peek view is, from the top of its strip to the line at its bottom, before it is rounded up to whole rows (THEMEDARK-405).
    pub peek_view_height: LogicalPixels,
    /// How high the strip above the editor of the peek view is, which is the height of its file tab with the border (THEMEDARK-402).
    pub peek_strip_height: LogicalPixels,
    /// The space before the text of the peek view's file tab, and after its last button (THEMEDARK-402).
    pub peek_tab_text_inset: LogicalPixels,
    /// The space between the text of the peek view's file tab and its buttons (THEMEDARK-402).
    pub peek_tab_button_gap: LogicalPixels,
    /// The diameter of a dot of the peek view (THEMEDARK-403).
    pub peek_dot_size: LogicalPixels,
    /// The space between two dots of the peek view (THEMEDARK-403).
    pub peek_dot_gap: LogicalPixels,
    /// How thick the ring of a dot is whose definition is not the one shown (THEMEDARK-403).
    pub peek_dot_ring: LogicalPixels,
    /// How far left of the peek view's right edge its row of dots ends (PEEK-010).
    pub peek_dots_right: LogicalPixels,
    /// How wide the bar beside the lines of the peeked definition is at 100% zoom (THEMEDARK-404).
    pub peek_definition_bar_width: LogicalPixels,
    /// How wide the left pane of the Containers window is, with its lists (THEMEDARK-500).
    pub containers_list_pane_width: LogicalPixels,
    /// How high a tab of a tab strip inside a tool window is, with its frame (THEMEDARK-502).
    pub tool_window_tab_height: LogicalPixels,
    /// The space between the frame of such a tab and its text, at each side (THEMEDARK-502).
    pub tool_window_tab_text_inset: LogicalPixels,
    /// How wide the column Name of the Containers window's Environment and Labels is (THEMEDARK-504).
    pub containers_name_column_width: LogicalPixels,
    /// How wide each column of the Containers window's Ports is but the last (THEMEDARK-505).
    pub containers_port_column_width: LogicalPixels,
    /// How wide the column Type of the Containers window's Volumes is (THEMEDARK-506).
    pub containers_volume_type_column_width: LogicalPixels,
    /// How wide the columns Source and Destination of the Containers window's Volumes are (THEMEDARK-506).
    pub containers_volume_path_column_width: LogicalPixels,
    /// How wide the column Permissions of the Containers window's Volumes is (THEMEDARK-506).
    pub containers_volume_permissions_column_width: LogicalPixels,
    /// How wide the column # of the Containers window's Layers is (THEMEDARK-507).
    pub containers_layer_number_column_width: LogicalPixels,
    /// How wide the column Size of the Containers window's Layers is (THEMEDARK-507).
    pub containers_layer_size_column_width: LogicalPixels,
    /// The ruler of Diagnostic Tools with its lines above and below (THEMEDARK-730).
    pub diagnostic_ruler_height: LogicalPixels,
    /// A short mark of that ruler (THEMEDARK-730).
    pub diagnostic_ruler_short_mark: LogicalPixels,
    /// A longer mark of that ruler (THEMEDARK-730).
    pub diagnostic_ruler_long_mark: LogicalPixels,
    /// The space between a line of that ruler and its label (THEMEDARK-730).
    pub diagnostic_ruler_label_gap: LogicalPixels,
    /// A handle at an end of the selected time (THEMEDARK-731).
    pub diagnostic_handle_width: LogicalPixels,
    /// The graph of the memory or the processor with its border (THEMEDARK-733).
    pub diagnostic_graph_height: LogicalPixels,
    /// The room at each side of a graph for its numbers (THEMEDARK-733).
    pub diagnostic_graph_side: LogicalPixels,
    /// The heading of a graph (THEMEDARK-733).
    pub diagnostic_graph_heading_height: LogicalPixels,
    /// The dot on the line of a graph under the pointer (THEMEDARK-734).
    pub diagnostic_pointer_dot: LogicalPixels,
    /// The dot of the legend (THEMEDARK-734).
    pub diagnostic_legend_dot: LogicalPixels,
    /// The dot of a single value (THEMEDARK-734).
    pub diagnostic_value_dot: LogicalPixels,
    /// How wide the mark of a garbage collection is at the top (THEMEDARK-735).
    pub diagnostic_collection_width: LogicalPixels,
    /// How high that mark is (THEMEDARK-735).
    pub diagnostic_collection_height: LogicalPixels,
    /// The track Events with its border (THEMEDARK-736).
    pub diagnostic_track_height: LogicalPixels,
    /// A bar in that track (THEMEDARK-736).
    pub diagnostic_bar_height: LogicalPixels,
    /// The colored edge of a bar (THEMEDARK-737).
    pub diagnostic_bar_edge: LogicalPixels,
    /// That edge at the bar under the pointer (THEMEDARK-737).
    pub diagnostic_bar_edge_pointed: LogicalPixels,
    /// The splitter between the graphs and the tabs, without the line above it (THEMEDARK-739).
    pub diagnostic_splitter_height: LogicalPixels,
    /// The bar with information (THEMEDARK-740, as the ones below).
    pub diagnostic_information_height: LogicalPixels,
    /// A heading of the tab Summary.
    pub diagnostic_summary_heading_height: LogicalPixels,
    /// A link of that tab.
    pub diagnostic_summary_link_height: LogicalPixels,
    /// The column of the tab Events with the mark of the present pause.
    pub diagnostic_mark_column_width: LogicalPixels,
    /// Its column Event.
    pub diagnostic_event_column_width: LogicalPixels,
    /// Its column Time.
    pub diagnostic_time_column_width: LogicalPixels,
    /// Its column Duration.
    pub diagnostic_duration_column_width: LogicalPixels,
    /// Its column Thread.
    pub diagnostic_thread_column_width: LogicalPixels,
    /// The search box of that tab.
    pub diagnostic_search_box_width: LogicalPixels,
    /// A row of that tab (THEMEDARK-740).
    pub diagnostic_event_row_height: LogicalPixels,
    /// The graphs' part of the height that they share with the tabs, until the user drags the splitter (THEMEDARK-740).
    pub diagnostic_graphs_fraction: f32,
    /// The snapshots' part of the width that they share with the view beside them in the Memory Profiler, until the user drags the splitter (MEMPROF-003).
    pub memory_profiler_snapshots_fraction: f32,
    /// The part of the width of Dominators that its chart has beside the tree, until the user drags the splitter (MEMPROF-070).
    pub memory_profiler_chart_fraction: f32,
    /// The part of the width of Similar Retention that the groups have beside the paths, until the user drags the splitter (MEMPROF-075).
    pub memory_profiler_groups_fraction: f32,
    /// From which width on the two parts of a view of the Memory Profiler stand side by side. In less the second one is below the first (MEMPROF-154).
    pub memory_profiler_side_by_side_width: LogicalPixels,
    /// The lowest that a list below rings gets in the Memory Profiler. With less room the rings and the list scroll together (MEMPROF-154).
    pub memory_profiler_list_minimum_height: LogicalPixels,
    /// The narrowest that the column with the names of programs, types or methods gets in the Memory Profiler, however narrow the document is (MEMPROF-007,
    /// MEMPROF-154).
    pub memory_profiler_name_column_minimum_width: LogicalPixels,
    /// A column with numbers in the Memory Profiler.
    pub memory_profiler_number_column_width: LogicalPixels,
    /// The column with the time at which a program was started.
    pub memory_profiler_time_column_width: LogicalPixels,
    /// How wide one of the upright bars of a snapshot is.
    pub memory_profiler_bar_width: LogicalPixels,
    /// How tall the bars of a snapshot are.
    pub memory_profiler_bar_height: LogicalPixels,
    /// How wide a box with an object is in the drawing of what holds an object in the Memory Profiler (MEMPROF-056).
    pub memory_profiler_box_width: LogicalPixels,
    /// How tall such a box is.
    pub memory_profiler_box_height: LogicalPixels,
    /// How far such boxes are apart.
    pub memory_profiler_box_gap: LogicalPixels,
    /// How large the head of an arrow between them is.
    pub memory_profiler_arrow_size: LogicalPixels,
    /// How wide and high a ring of the overview of a snapshot is (MEMPROF-066).
    pub memory_profiler_ring_size: LogicalPixels,
    /// How thick such a ring is.
    pub memory_profiler_ring_thickness: LogicalPixels,
    /// How far the parts of such a ring are apart.
    pub memory_profiler_ring_gap: LogicalPixels,
    /// How wide the list beside such a ring wants to be at least. With less room it, or the whole second ring, goes below.
    pub memory_profiler_ring_list_width: LogicalPixels,
    /// How wide the column with the sizes in that list is.
    pub memory_profiler_size_column_width: LogicalPixels,
    /// How large the mark is that shows the color of a part beside its name.
    pub memory_profiler_mark_size: LogicalPixels,
    /// How high the memory over the time is in the Memory Profiler (MEMPROF-021).
    pub memory_profiler_graph_height: LogicalPixels,
    /// How wide the legend beside it is (MEMPROF-022).
    pub memory_profiler_legend_width: LogicalPixels,
    /// How high the marks of the garbage collections below it are.
    pub memory_profiler_collection_height: LogicalPixels,
    /// How high the strip with the whole time below it is (MEMPROF-018).
    pub memory_profiler_strip_height: LogicalPixels,
    /// How wide the two ends of the frame in this strip are, at which it can be pulled.
    pub memory_profiler_strip_handle: LogicalPixels,
    /// How wide the tile of a snapshot is (MEMPROF-019).
    pub memory_profiler_tile_width: LogicalPixels,
    /// How strong the color of a snapshot is for its objects, for the rest of its heap and for the rest of its process (MEMPROF-019).
    pub memory_profiler_tile_shades: [f32; 3],
    /// How wide the dialog Snapshot on Condition of the Memory Profiler is (MEMPROF-026).
    pub memory_profiler_condition_dialog_width: LogicalPixels,
    /// How wide the boxes for its numbers are.
    pub memory_profiler_condition_box_width: LogicalPixels,
    /// How wide the units behind them are.
    pub memory_profiler_condition_unit_width: LogicalPixels,
    /// How high a bar in the comparison of two snapshots is (MEMPROF-046).
    pub memory_profiler_comparison_height: LogicalPixels,
    /// How high the bar is that shows how full a part of the heap is (MEMPROF-068).
    pub memory_profiler_fill_height: LogicalPixels,
    /// The part of the width of a NuGet window that its list has at first (NUGET-006).
    pub packages_list_fraction: f32,
    /// The size of the text of the page names in a NuGet window (NUGET-003).
    pub packages_page_name_size: LogicalPixels,
    /// The size of the text of the heading of a NuGet window, and of the name in its details (NUGET-003, NUGET-020).
    pub packages_heading_size: LogicalPixels,
    /// The size of the text of a package's name in the list (NUGET-010).
    pub packages_package_name_size: LogicalPixels,
    /// The room at the left and right of the lines at the top of a NuGet window (NUGET-005).
    pub packages_inset: LogicalPixels,
    /// The room between two page names (NUGET-003).
    pub packages_page_gap: LogicalPixels,
    /// The height of each of the two lines at the top (NUGET-003, NUGET-005).
    pub packages_line_height: LogicalPixels,
    /// The room between two controls that belong together.
    pub packages_control_gap: LogicalPixels,
    /// The width of the search box (NUGET-005).
    pub packages_search_box_width: LogicalPixels,
    /// The width of the box with the package source (NUGET-005).
    pub packages_source_box_width: LogicalPixels,
    /// The height of a row of the list (NUGET-010).
    pub packages_row_height: LogicalPixels,
    /// The height of the heading of a group, and the room above the first row (NUGET-012).
    pub packages_group_height: LogicalPixels,
    /// The size of a package's icon (NUGET-010).
    pub packages_icon_size: LogicalPixels,
    /// The left edge of the icon in a row (NUGET-010).
    pub packages_icon_left: LogicalPixels,
    /// The left edge of the text in a row (NUGET-010).
    pub packages_text_left: LogicalPixels,
    /// The left edge of the check box in a row of Updates (NUGET-014).
    pub packages_check_box_left: LogicalPixels,
    /// The height of each version in a row, with the button beside it (NUGET-012, NUGET-015).
    pub packages_version_height: LogicalPixels,
    /// The room at the right of the versions, for the buttons of the row (NUGET-015).
    pub packages_version_right: LogicalPixels,
    /// The height of the badge with the number of updates (NUGET-004).
    pub packages_badge_height: LogicalPixels,
    /// The width of that badge with one digit (NUGET-004).
    pub packages_badge_width: LogicalPixels,
    /// The height of the line above the updates (NUGET-014).
    pub packages_strip_height: LogicalPixels,
    /// The width of the buttons Install, Update and Uninstall (NUGET-021).
    pub packages_button_width: LogicalPixels,
    /// The height of those buttons (NUGET-021).
    pub packages_button_height: LogicalPixels,
    /// The room around the details (NUGET-020).
    pub packages_details_inset: LogicalPixels,
    /// The width of the labels in the details (NUGET-021, NUGET-026).
    pub packages_label_width: LogicalPixels,
    /// The height of the table of the projects with its heading (NUGET-096).
    pub packages_projects_height: LogicalPixels,
    /// The height of a row of that table (NUGET-096).
    pub packages_project_row_height: LogicalPixels,
    /// The width of its columns Version and Installed (NUGET-096).
    pub packages_project_version_width: LogicalPixels,
    /// The width of its column Package Level (NUGET-096).
    pub packages_project_level_width: LogicalPixels,
    /// The width of the border between the list and the details (NUGET-006).
    pub packages_splitter_width: LogicalPixels,
    /// The room below a paragraph of a README (NUGET-026).
    pub packages_text_gap: LogicalPixels,
    /// How far each level of a list in a README, and of the dependencies, begins further to the right (NUGET-026).
    pub packages_text_indent: LogicalPixels,
    /// The size of the text of the largest heading in a README (THEMEDARK-801).
    pub packages_large_text_heading: LogicalPixels,
    /// The size of the text of the second largest heading (THEMEDARK-801).
    pub packages_middle_text_heading: LogicalPixels,
    /// The size of the text of all smaller headings (THEMEDARK-801).
    pub packages_small_text_heading: LogicalPixels,
    /// How many times as large as usual all this is, which is 1 but over a text that is zoomed ([`crate::Theme::over_text_at`]). For the few distances that
    /// are part of a drawing and no size of the theme.
    pub zoom_factor: f32,
}

impl ThemeMetrics {
    /// Returns the metrics with those of a menu with a title in the place of those of other menus (THEMEDARK-811).
    pub(crate) const fn of_titled_menu(mut self) -> Self {
        self.menu_icon_column = self.titled_menu_icon_column;
        self.menu_vertical_padding = self.titled_menu_vertical_padding;
        self.menu_shortcut_gap = self.quick_action_menu_label_gap;
        self
    }

    /// Returns the metrics with those of the menu of the quick actions in the place of those of other menus (QUICKACT-007).
    pub(crate) const fn of_quick_action_menu(mut self) -> Self {
        self.menu_row_height = self.quick_action_menu_row_height;
        self.menu_row_text_top = self.quick_action_menu_row_text_top;
        self.menu_separator_height = self.quick_action_menu_separator_height;
        self.menu_icon_column = self.quick_action_menu_icon_column;
        self.menu_shortcut_gap = self.quick_action_menu_label_gap;
        self
    }

    /// Returns the metrics with everything `factor` times as large that the box over the editor, its lists, its menu and its tooltips are drawn with
    /// (QUICKFIND-039), and the completion list (COMPLETION-109). How wide the box is stays the width at 100%.
    pub(crate) fn over_text_at(mut self, factor: f32) -> Self {
        for size in [
            &mut self.find_box_gap,
            &mut self.find_box_line_height,
            &mut self.find_box_text_left,
            &mut self.find_box_text_height,
            &mut self.find_box_text_inset,
            &mut self.find_box_buttons_width,
            &mut self.find_box_new_text_gap,
            &mut self.find_box_caret_height,
            &mut self.find_box_text_button_width,
            &mut self.find_box_arrow_width,
            &mut self.find_box_switch_size,
            &mut self.find_box_button_gap,
            &mut self.find_box_menu_button_width,
            &mut self.find_box_option_size,
            &mut self.find_box_expressions_width,
            &mut self.find_box_place_right,
            &mut self.find_box_place_inset,
            &mut self.find_box_grip_size,
            &mut self.find_box_grip_area,
            &mut self.find_box_text_list_difference,
            &mut self.find_box_text_row_height,
            &mut self.find_box_place_row_height,
            &mut self.toolbar_button_width,
            &mut self.icon_size,
            &mut self.menu_row_height,
            &mut self.menu_row_text_top,
            &mut self.menu_shortcut_gap,
            &mut self.menu_icon_column,
            &mut self.menu_trailing_space,
            &mut self.menu_separator_height,
            &mut self.menu_vertical_padding,
            &mut self.tooltip_height,
            &mut self.tooltip_line_height,
            &mut self.tooltip_text_inset,
            &mut self.tooltip_wrap_width,
            &mut self.dialog_text_box_text_inset,
        ] {
            *size = LogicalPixels::new(size.get() * factor);
        }
        self.scale_completion_list(factor);
        self.zoom_factor *= factor;
        self
    }

    /// Makes everything `factor` times as large that the completion list and its description box are drawn with, their borders too (COMPLETION-109). Like
    /// the rows of the editor beneath, each length stays a whole number of pixels, so the most rows in view are measured in the rows as they are then.
    fn scale_completion_list(&mut self, factor: f32) {
        let rows_in_view = |metrics: &Self, row_height: f32| metrics.completion_rows_max_height.get() * row_height / metrics.completion_row_height.get();
        let whole = |size: LogicalPixels| LogicalPixels::new((size.get() * factor).round().max(1.0));
        self.completion_rows_max_height = LogicalPixels::new(rows_in_view(self, whole(self.completion_row_height).get()));
        for size in [
            &mut self.completion_row_height,
            &mut self.completion_border_width,
            &mut self.completion_icon_column_width,
            &mut self.completion_icon_size,
            &mut self.completion_text_inset,
            &mut self.completion_gap_below_line,
            &mut self.completion_scroll_bar_width,
            &mut self.completion_scroll_thumb_width,
            &mut self.completion_filter_bar_height,
            &mut self.completion_filter_button_size,
            &mut self.completion_filter_button_pitch,
            &mut self.completion_expander_separator_width,
            &mut self.completion_typed_text_line_width,
            &mut self.completion_description_padding_left,
            &mut self.completion_description_padding_top,
            &mut self.completion_description_padding_right,
            &mut self.completion_description_line_height,
        ] {
            *size = whole(*size);
        }
    }
}
