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
    /// A splitter between docked panes or beside a window slid into view while the button is held on it (THEMEDARK-540).
    pub splitter_pressed: ThemeColor,
    /// The line that follows the pointer while such a splitter is dragged (THEMEDARK-541).
    pub splitter_line: ThemeColor,
    /// The same line beside a window slid into view at the left edge (THEMEDARK-541).
    pub slid_out_left_splitter_line: ThemeColor,
    /// The accent: the line of the tool window tab that is shown (DOCK-073) and the border of checked toolbar buttons.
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
    /// The fill of a checked toolbar button under the pointer (THEMEDARK-125).
    pub toolbar_checked_hover_fill: ThemeColor,
    /// The fill of a toolbar button while it is pressed (THEMEDARK-124).
    pub toolbar_pressed_fill: ThemeColor,
    /// The search box's fill.
    pub search_box_fill: ThemeColor,
    /// The search box's border.
    pub search_box_border: ThemeColor,
    /// The search box's fill while the pointer rests on it (THEMEDARK-115).
    pub search_box_hover_fill: ThemeColor,
    /// The search box's fill while it has the focus (THEMEDARK-114).
    pub search_box_focused_fill: ThemeColor,
    /// The search box's border while it has the focus (THEMEDARK-114).
    pub search_box_focused_border: ThemeColor,
    /// The search box's fill while it holds text and does not have the focus (THEMEDARK-114).
    pub search_box_with_text_fill: ThemeColor,
    /// The text typed into a search box (THEMEDARK-116).
    pub search_box_text: ThemeColor,
    /// The caret of a search box (THEMEDARK-116).
    pub search_box_caret: ThemeColor,
    /// The fill behind the selected text of a search box (THEMEDARK-116).
    pub search_box_selection_fill: ThemeColor,
    /// The fill behind the part of a name that a search found (THEMEDARK-118).
    pub search_match_fill: ThemeColor,
    /// The fill behind the name of a symbol in the lines of code that use it (FINDREF-008).
    pub found_name_fill: ThemeColor,
    /// The heading of a search box's option list (THEMEDARK-119).
    pub search_option_heading: ThemeColor,
    /// An option's label in a search box's option list (THEMEDARK-119).
    pub search_option_text: ThemeColor,
    /// The fill of a check box (THEMEDARK-120).
    pub check_box_fill: ThemeColor,
    /// The border of a check box (THEMEDARK-120).
    pub check_box_border: ThemeColor,
    /// The fill of a check box under the pointer (THEMEDARK-120).
    pub check_box_hover_fill: ThemeColor,
    /// The border of a check box under the pointer (THEMEDARK-120).
    pub check_box_hover_border: ThemeColor,
    /// The fill of the box of Go To All (GOTOALL-002).
    pub go_to_all_fill: ThemeColor,
    /// The border of the box of Go To All (GOTOALL-002).
    pub go_to_all_border: ThemeColor,
    /// The fill of the row of Go To All that is selected or under the pointer (GOTOALL-011).
    pub go_to_all_row_fill: ThemeColor,
    /// The border of the selected row of Go To All (GOTOALL-011).
    pub go_to_all_selected_row_border: ThemeColor,
    /// The fill of a dialog that is as large as a window of its own (specs/shell/new-project.md, Measurements).
    pub wide_dialog_fill: ThemeColor,
    /// The fill behind a list whose rows are cards (specs/shell/new-project.md, Measurements).
    pub card_list_fill: ThemeColor,
    /// The fill of the selected card while its list does not have the focus (specs/shell/new-project.md, Measurements).
    pub card_unfocused_selection_fill: ThemeColor,
    /// The fill of the small labels in a card (specs/shell/new-project.md, Measurements).
    pub card_label_fill: ThemeColor,
    /// The border of a wrong box in the dialog for new projects, and the sentence below it (specs/shell/new-project.md, Measurements).
    pub project_dialog_wrong_box: ThemeColor,
    /// The fill of the selected tree row while the tree does not have the focus (THEMEDARK-122).
    pub unfocused_selection_fill: ThemeColor,
    /// The fill of the tree row that a dragged item would be dropped on (THEMEDARK-281).
    pub drop_target_fill: ThemeColor,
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
    /// The border of a menu with a title (THEMEDARK-811).
    pub titled_menu_border: ThemeColor,
    /// The fill of the box beside such a menu, which has the whole text of the selected row.
    pub titled_menu_side_fill: ThemeColor,
    /// The frame of the glyph of the quick actions while the pointer is on it or its menu is open. Its fill is that of menus.
    pub quick_action_border: ThemeColor,
    /// The frame of the arrow in the row of the quick actions that has a preview beside it.
    pub quick_action_arrow_border: ThemeColor,
    /// The line below the heading of that preview.
    pub quick_action_heading_line: ThemeColor,
    /// The ground of a changed place in the code of the dialog Preview Changes (QUICKACT-011).
    pub previewed_change_fill: ThemeColor,
    /// The frame around that ground.
    pub previewed_change_border: ThemeColor,
    /// The fill of a heading row in the list that opens from an inheritance margin icon (THEMEDARK-334).
    pub inheritance_menu_heading_fill: ThemeColor,
    /// The arrows of that list's scroll bar (THEMEDARK-334).
    pub inheritance_menu_scroll_arrow: ThemeColor,
    /// The scroll bar track.
    pub scroll_bar_track: ThemeColor,
    /// The scroll bar thumb.
    pub scroll_bar_thumb: ThemeColor,
    /// The thumb of a scroll bar under the pointer and while it is dragged (THEMEDARK-813).
    pub scroll_bar_thumb_lit: ThemeColor,
    /// The arrows at the ends of a scroll bar.
    pub scroll_bar_arrow: ThemeColor,
    /// An arrow under the pointer and while it is held (THEMEDARK-812).
    pub scroll_bar_arrow_lit: ThemeColor,
    /// The square around such an arrow (THEMEDARK-812).
    pub scroll_bar_arrow_lit_fill: ThemeColor,
    /// The square between the vertical and the horizontal scroll bar of a tree (THEMEDARK-126).
    pub scroll_bar_corner: ThemeColor,
    /// The fill of the solution name badge.
    pub badge_fill: ThemeColor,
    /// The status bar's fill.
    pub status_bar_fill: ThemeColor,
    /// The status bar's text.
    pub status_bar_text: ThemeColor,
    /// The fill of a status bar item under the pointer (THEMEDARK-301).
    pub status_bar_item_hover_fill: ThemeColor,
    /// The completed part of a progress bar in the status bar (THEMEDARK-219).
    pub status_bar_progress_filled: ThemeColor,
    /// The rest of a progress bar in the status bar (THEMEDARK-219).
    pub status_bar_progress_rest: ThemeColor,
    /// The border at the top, right and bottom of that rest (THEMEDARK-219).
    pub status_bar_progress_border: ThemeColor,
    /// The word New after a setting that the user has not seen yet (THEMEDARK-244).
    pub options_new_mark: ThemeColor,
    /// The border of a box on a page of the options window whose input is wrong (THEMEDARK-244).
    pub options_wrong_input_border: ThemeColor,
    /// What dims the icon of a button above a list of the options window that cannot be used now.
    pub options_list_tool_wash: ThemeColor,
    /// The warning dot on the icon of a status bar item (THEMEDARK-247).
    pub status_bar_warning_dot: ThemeColor,
    /// The surface of the document area when it shows a document.
    pub editor_surface: ThemeColor,
    /// The bar of an auto-hidden tool window tab.
    pub auto_hide_bar: ThemeColor,
    /// The fill of a dock target of the cross (DOCK-013), partly transparent.
    pub dock_target_fill: ThemeColor,
    /// The border of a dock target of the cross.
    pub dock_target_border: ThemeColor,
    /// The window glyph inside a dock target.
    pub dock_target_glyph: ThemeColor,
    /// The fill of the plate behind the cross of dock targets, partly transparent.
    pub dock_plate_fill: ThemeColor,
    /// The border of the plate behind the cross of dock targets.
    pub dock_plate_border: ThemeColor,
    /// The fill of a dock target at an edge, which lets more shine through than one of the cross (DOCK-015).
    pub edge_target_fill: ThemeColor,
    /// The border of a dock target at an edge.
    pub edge_target_border: ThemeColor,
    /// The fill of the plate behind a dock target at an edge, partly transparent.
    pub edge_plate_fill: ThemeColor,
    /// The border of the plate behind a dock target at an edge.
    pub edge_plate_border: ThemeColor,
    /// The fill of the drop preview: the accent color, partly transparent (DOCK-016).
    pub drop_preview_fill: ThemeColor,
    /// The border of the drop preview.
    pub drop_preview_border: ThemeColor,
    /// The document tab color Lavender (THEMEDARK-290). A tab color is the active tab's fill, an inactive tab's stripe and the line under the tab strip
    /// (DOCWELL-013).
    pub document_tab_lavender: ThemeColor,
    /// The document tab color Gold (THEMEDARK-290).
    pub document_tab_gold: ThemeColor,
    /// The document tab color Cyan (THEMEDARK-290).
    pub document_tab_cyan: ThemeColor,
    /// The document tab color Burgundy (THEMEDARK-290).
    pub document_tab_burgundy: ThemeColor,
    /// The document tab color Green (THEMEDARK-290).
    pub document_tab_green: ThemeColor,
    /// The document tab color Brown (THEMEDARK-290).
    pub document_tab_brown: ThemeColor,
    /// The document tab color Royal Blue (THEMEDARK-290).
    pub document_tab_royal_blue: ThemeColor,
    /// The document tab color Pumpkin (THEMEDARK-290).
    pub document_tab_pumpkin: ThemeColor,
    /// The document tab color Gray (THEMEDARK-290).
    pub document_tab_gray: ThemeColor,
    /// The document tab color Volt (THEMEDARK-290).
    pub document_tab_volt: ThemeColor,
    /// The document tab color Teal (THEMEDARK-290), the color of C# files (THEMEDARK-037).
    pub document_tab_teal: ThemeColor,
    /// The document tab color Magenta (THEMEDARK-290).
    pub document_tab_magenta: ThemeColor,
    /// The document tab color Pink (THEMEDARK-290).
    pub document_tab_pink: ThemeColor,
    /// The fill of an active document tab without a color, and of the highlighted row of one in the tab list (THEMEDARK-182, DOCWELL-040).
    pub document_tab_uncolored_fill: ThemeColor,
    /// The label on [`Self::document_tab_uncolored_fill`] (THEMEDARK-182, DOCWELL-040).
    pub document_tab_uncolored_text: ThemeColor,
    /// The fill of an inactive document tab (THEMEDARK-038).
    pub document_tab_inactive: ThemeColor,
    /// The label of an inactive document tab (THEMEDARK-038).
    pub document_tab_inactive_text: ThemeColor,
    /// The label of the active document tab (DOCWELL-005).
    pub document_tab_active_text: ThemeColor,
    /// The document well's border (THEMEDARK-046).
    pub document_well_border: ThemeColor,
    /// The bar over the triangle of the tab list button, as light as the other glyphs of the buttons there (THEMEDARK-063, DOCWELL-015).
    pub tab_strip_button_glyph: ThemeColor,
    /// The same bar while the button is pressed (THEMEDARK-065, DOCWELL-028).
    pub tab_strip_button_pressed_glyph: ThemeColor,
    /// The fill behind a document tab strip button while its list is open: the pressed look (THEMEDARK-065, DOCWELL-028).
    pub tab_strip_button_pressed_fill: ThemeColor,
    /// The fill of the document tab list (THEMEDARK-064, DOCWELL-029).
    pub document_tab_list_fill: ThemeColor,
    /// The border of the document tab list (THEMEDARK-064, DOCWELL-029).
    pub document_tab_list_border: ThemeColor,
    /// The shadow along the right and bottom sides of the document tab list (THEMEDARK-064, DOCWELL-029).
    pub document_tab_list_shadow: ThemeColor,
    /// The names in the document tab list (THEMEDARK-064, DOCWELL-030).
    pub document_tab_list_text: ThemeColor,
    /// Editor text without coloring (THEMEDARK-050).
    pub editor_text: ThemeColor,
    /// How opaque the text of unnecessary code is, from 0 to 255, whatever its color (THEMEDARK-550).
    pub faded_text_opacity: u8,
    /// How opaque the icon and the status glyph of an item that was cut are, from 0 to 255 (THEMEDARK-280).
    pub cut_icon_opacity: u8,
    /// The dots and arrows of visible white space (THEMEDARK-595).
    pub white_space_mark: ThemeColor,
    /// The code of a character that cannot be seen, and the box around it (THEMEDARK-596).
    pub character_placeholder: ThemeColor,
    /// The wavy line under an error (THEMEDARK-590).
    pub error_line: ThemeColor,
    /// The wavy line under a warning (THEMEDARK-591).
    pub warning_line: ThemeColor,
    /// The wavy line under a message (THEMEDARK-592).
    pub message_line: ThemeColor,
    /// The mark of a message in the vertical scroll bar (THEMEDARK-593). Those of errors and warnings have the colors of their lines.
    pub scroll_bar_message_mark: ThemeColor,
    /// Line numbers (THEMEDARK-051).
    pub line_number: ThemeColor,
    /// The caret line's number (THEMEDARK-051).
    pub line_number_current: ThemeColor,
    /// The fill of every other note in the margin left of a text (GITLINK-040).
    pub notes_margin_fill: ThemeColor,
    /// The fill of the notes between those (GITLINK-040).
    pub notes_margin_other_fill: ThemeColor,
    /// The fill of the note beside the caret (GITLINK-040).
    pub notes_margin_caret_fill: ThemeColor,
    /// The text of the note beside the caret, its link too (GITLINK-040).
    pub notes_margin_caret_text: ThemeColor,
    /// The fill of the editor's indicator margin (THEMEDARK-052).
    pub indicator_margin: ThemeColor,
    /// The outlining expander glyphs (THEMEDARK-053).
    pub outlining_glyph: ThemeColor,
    /// An outlining region's line and end tick (THEMEDARK-053, EDITOR-012).
    pub outlining_line: ThemeColor,
    /// The text of reference hints above declarations (REFHINT-003).
    pub reference_hint_text: ThemeColor,
    /// The box with the list of references that a reference hint opens (REFHINT-053).
    pub reference_list_fill: ThemeColor,
    /// The border of that box and of its pointer (REFHINT-053).
    pub reference_list_border: ThemeColor,
    /// The dashes of structure guide lines (THEMEDARK-054).
    pub structure_guide: ThemeColor,
    /// The border of the box around the caret's line (THEMEDARK-055).
    pub caret_line_border: ThemeColor,
    /// The fill of selected text (THEMEDARK-056).
    pub selection_fill: ThemeColor,
    /// The caret (THEMEDARK-057; the capture is likely darkened, so a lighter value).
    pub caret: ThemeColor,
    /// The caret over the character that typing would replace, while overwriting (THEMEDARK-580).
    pub overwrite_caret: ThemeColor,
    /// The fill of a collapsed region's row (THEMEDARK-058).
    pub collapsed_row_fill: ThemeColor,
    /// The border of a collapsed region's box (THEMEDARK-058).
    pub collapsed_box_border: ThemeColor,
    /// The text in a collapsed region's box (THEMEDARK-058).
    pub collapsed_box_text: ThemeColor,
    /// The mark of "File changes" beside lines with changes that are not saved (THEMEDARK-059).
    pub change_mark: ThemeColor,
    /// The mark of "File changes" beside lines with changes that are saved (THEMEDARK-059).
    pub change_mark_saved: ThemeColor,
    /// The mark of "Git changes" beside added lines (THEMEDARK-291).
    pub change_mark_added: ThemeColor,
    /// The mark of "Git changes" beside changed lines (THEMEDARK-291).
    pub change_mark_changed: ThemeColor,
    /// The diagonal stripes across the mark of changed lines and the stripes of their hollow mark (THEMEDARK-291).
    pub change_mark_changed_stripes: ThemeColor,
    /// The mark of "Git changes" where lines were deleted (THEMEDARK-291).
    pub change_mark_deleted: ThemeColor,
    /// A line of a comparison that only the left text has, without marked words, and the strip with the sign beside every such line (COMPARE-030).
    pub comparison_removed_line: ThemeColor,
    /// Such a line with marked words.
    pub comparison_removed_line_with_words: ThemeColor,
    /// The marked words in it.
    pub comparison_removed_word: ThemeColor,
    /// The border of those words.
    pub comparison_removed_word_border: ThemeColor,
    /// A line of a comparison that only the right text has, without marked words, and the strip with the sign beside every such line (COMPARE-030).
    pub comparison_added_line: ThemeColor,
    /// Such a line with marked words.
    pub comparison_added_line_with_words: ThemeColor,
    /// The marked words in it.
    pub comparison_added_word: ThemeColor,
    /// The border of those words.
    pub comparison_added_word_border: ThemeColor,
    /// The slanted lines where one text of a comparison has no line beside one of the other (COMPARE-033).
    pub comparison_filler_line: ThemeColor,
    /// The fill of the lines of an open conflict in the upper texts of the merge editor.
    pub merge_open_line: ThemeColor,
    /// The fill of the changed words in them.
    pub merge_open_word: ThemeColor,
    /// The fill of the lines of an open conflict in the result.
    pub merge_open_result: ThemeColor,
    /// The fill of lines that are taken, and of those in the result that are decided.
    pub merge_taken_line: ThemeColor,
    /// The fill of the changed words in lines that are taken.
    pub merge_taken_word: ThemeColor,
    /// The text of lines that are not taken.
    pub merge_left_out_text: ThemeColor,
    /// The fill of the changed words in them.
    pub merge_left_out_word: ThemeColor,
    /// The fill of current lines that are equal on both sides.
    pub merge_equal_line: ThemeColor,
    /// The dashed line around the block that holds the caret.
    pub merge_block_border: ThemeColor,
    /// The thin lines where a side of an open conflict has no lines.
    pub merge_open_hatch: ThemeColor,
    /// The thin lines where a side has no lines, once that is decided, and the bracket beside a decided block.
    pub merge_decided_hatch: ThemeColor,
    /// The thin lines where the side that has no lines is taken.
    pub merge_taken_hatch: ThemeColor,
    /// The bracket beside an open conflict.
    pub merge_open_bracket: ThemeColor,
    /// The outline and the mark of the check boxes in the merge editor.
    pub merge_box_border: ThemeColor,
    /// What fills these check boxes, and the splitters.
    pub merge_box_fill: ThemeColor,
    /// What fills the two buttons in the line of counts.
    pub merge_counts_button: ThemeColor,
    /// What fills the bar above a text with conflicts.
    pub merge_conflict_bar: ThemeColor,
    /// The signs beside the lines of a comparison that differ (COMPARE-031).
    pub comparison_sign: ThemeColor,
    /// The fill of the mark of removed lines in the scroll bar.
    pub comparison_removed_scroll_mark: ThemeColor,
    /// The border of that mark.
    pub comparison_removed_scroll_mark_border: ThemeColor,
    /// The fill of the mark of added lines in the scroll bar.
    pub comparison_added_scroll_mark: ThemeColor,
    /// The border of that mark.
    pub comparison_added_scroll_mark_border: ThemeColor,
    /// The ground of the overview margin of a comparison (COMPARE-092).
    pub comparison_overview_background: ThemeColor,
    /// The two columns in it.
    pub comparison_overview_column: ThemeColor,
    /// The marks of removed lines in the column of the left text.
    pub comparison_overview_removed_mark: ThemeColor,
    /// The marks of added lines in the column of the right text.
    pub comparison_overview_added_mark: ThemeColor,
    /// The frame around what is in view.
    pub comparison_overview_frame: ThemeColor,
    /// The fill of the editor's bottom bar (THEMEDARK-060).
    pub editor_bottom_bar: ThemeColor,
    /// The fill of the bottom bar's zoom box (THEMEDARK-060).
    pub zoom_box_fill: ThemeColor,
    /// The border of the bottom bar's zoom box (THEMEDARK-060).
    pub zoom_box_border: ThemeColor,
    /// The text of the editor's bottom bar (THEMEDARK-060).
    pub editor_bottom_bar_text: ThemeColor,
    /// The caret's mark in the vertical scroll bar (THEMEDARK-061).
    pub scroll_bar_caret_mark: ThemeColor,
    /// The mark behind a match of a search, through which the editor's background shows (THEMEDARK-324).
    pub find_match: ThemeColor,
    /// The mark of a match in the vertical scroll bar (THEMEDARK-325).
    pub find_match_scroll_bar: ThemeColor,
    /// The marks of a line that ran in the tests, with every way through it (THEMEDARK-260, as the five below).
    pub coverage_covered: ThemeColor,
    /// Those of a line that ran, but not with every way through it.
    pub coverage_partially_covered: ThemeColor,
    /// Those of a line that did not run.
    pub coverage_uncovered: ThemeColor,
    /// Those of code that was changed since the tests ran.
    pub coverage_changed: ThemeColor,
    /// Those of code that was added since.
    pub coverage_new: ThemeColor,
    /// Those of code that is left out.
    pub coverage_not_included: ThemeColor,
    /// The mark behind the match that is selected, in place of [`Self::find_match`] (THEMEDARK-326).
    pub find_match_selected: ThemeColor,
    /// The mark behind the declaration of the symbol at the caret (THEMEDARK-329).
    pub symbol_definition: ThemeColor,
    /// The border of that mark (THEMEDARK-329).
    pub symbol_definition_border: ThemeColor,
    /// The mark behind every other place where that symbol is used (THEMEDARK-330).
    pub symbol_reference: ThemeColor,
    /// The border of that mark (THEMEDARK-330).
    pub symbol_reference_border: ThemeColor,
    /// The mark over the other places of a text that is selected, through which what is behind it shows (THEMEDARK-331).
    pub selected_text_match: ThemeColor,
    /// The mark of such a place in the vertical scroll bar (THEMEDARK-332).
    pub selected_text_match_scroll_bar: ThemeColor,
    /// The mark behind the bracket at the caret and its partner (THEMEDARK-562).
    pub matching_bracket: ThemeColor,
    /// The border of that mark (THEMEDARK-562).
    pub matching_bracket_border: ThemeColor,
    /// The brackets by how many pairs are around them, the first color again after the last (THEMEDARK-563).
    pub bracket_levels: [ThemeColor; 4],
    /// The mark behind a match of a search in the Output window (QUICKFIND-036).
    pub output_find_match: ThemeColor,
    /// The mark behind the match there that is selected, in place of [`Self::output_find_match`] (QUICKFIND-036).
    pub output_find_match_selected: ThemeColor,
    /// The fill behind the part of a text that a search is limited to (THEMEDARK-328).
    pub searched_area: ThemeColor,
    /// The border around each line of it (THEMEDARK-328).
    pub searched_area_border: ThemeColor,
    /// The box over the editor that finds text (THEMEDARK-320, as the next three).
    pub find_box_fill: ThemeColor,
    /// Its border at the left, the right and the bottom.
    pub find_box_border: ThemeColor,
    /// The line along its bottom edge while it has the focus.
    pub find_box_focus_line: ThemeColor,
    /// The grip of the box, and the number of matches in it (THEMEDARK-327).
    pub find_box_glyph: ThemeColor,
    /// A button of the box under the pointer (THEMEDARK-320).
    pub find_box_hover_fill: ThemeColor,
    /// The frame of an option of the box that is on (THEMEDARK-321).
    pub find_box_option_frame: ThemeColor,
    /// The search text in the box (THEMEDARK-322).
    pub find_box_text_fill: ThemeColor,
    /// The border of the search text when it finds nothing or is a wrong expression (THEMEDARK-327).
    pub find_box_wrong_border: ThemeColor,
    /// The search text while its list is open (THEMEDARK-322), and the line in that list.
    pub find_box_text_open_fill: ThemeColor,
    /// The fill of the new text in the form with Replace.
    pub find_box_new_text_fill: ThemeColor,
    /// Its border.
    pub find_box_new_text_border: ThemeColor,
    /// The hint in it while it is empty.
    pub find_box_new_text_hint: ThemeColor,
    /// The letters in the box and in its lists (THEMEDARK-322, THEMEDARK-323).
    pub find_box_text: ThemeColor,
    /// The heading in the list of earlier texts (specs/search/quick-find.md, Measurements).
    pub find_box_heading: ThemeColor,
    /// The control that says where to search, while its list is open (THEMEDARK-323, as the next three).
    pub find_box_place_open_fill: ThemeColor,
    /// The arrow's part of that control then.
    pub find_box_place_open_arrow_fill: ThemeColor,
    /// The border of the list of places.
    pub find_box_place_list_border: ThemeColor,
    /// The row of the place that is searched.
    pub find_box_chosen_place_fill: ThemeColor,
    /// The completion list's background, behind the rows and the filter bar (THEMEDARK-092).
    pub completion_list_fill: ThemeColor,
    /// The 1 px border around the completion list (THEMEDARK-093).
    pub completion_list_border: ThemeColor,
    /// The line above the completion list's filter bar (THEMEDARK-093).
    pub completion_filter_bar_line: ThemeColor,
    /// The separator after the completion list's expander button (THEMEDARK-093).
    pub completion_expander_separator: ThemeColor,
    /// The line under the typed-text row of suggestion mode (THEMEDARK-093).
    pub completion_typed_text_line: ThemeColor,
    /// The fill of a fully selected completion item (THEMEDARK-094).
    pub completion_selected_row_fill: ThemeColor,
    /// The outline of a softly selected completion item (THEMEDARK-094).
    pub completion_soft_selection_outline: ThemeColor,
    /// A completion item's name, its matched letters included (THEMEDARK-095).
    pub completion_item_text: ThemeColor,
    /// A completion item's secondary text, such as a namespace or a snippet's title (THEMEDARK-095).
    pub completion_secondary_text: ThemeColor,
    /// The text of the fully selected completion item (THEMEDARK-096).
    pub completion_selected_item_text: ThemeColor,
    /// The fill of a completion filter button that is on (THEMEDARK-097).
    pub completion_filter_button_on_fill: ThemeColor,
    /// The fill of the completion list's expander button while it is on (THEMEDARK-097).
    pub completion_expander_on_fill: ThemeColor,
    /// The fill of a completion filter button under the pointer (THEMEDARK-097).
    pub completion_filter_button_hover_fill: ThemeColor,
    /// The color a dimmed completion filter button's glyph is drawn toward (THEMEDARK-098).
    pub completion_filter_button_dimmed: ThemeColor,
    /// The fill of the completion item's description box (THEMEDARK-099).
    pub completion_description_fill: ThemeColor,
    /// The border of the completion item's description box (THEMEDARK-100).
    pub completion_description_border: ThemeColor,
    /// The plain text of the completion item's description box (THEMEDARK-101).
    pub completion_description_text: ThemeColor,
    /// The fill of the box about the parameters of a call (THEMEDARK-790).
    pub parameter_info_fill: ThemeColor,
    /// The border of the box about the parameters of a call (THEMEDARK-790).
    pub parameter_info_border: ThemeColor,
    /// The plain text of the box about the parameters of a call (THEMEDARK-790).
    pub parameter_info_text: ThemeColor,
    /// The fill of the box for a new name and of its field (THEMEDARK-600).
    pub rename_box_fill: ThemeColor,
    /// The border of the box for a new name (THEMEDARK-600).
    pub rename_box_border: ThemeColor,
    /// The border of the field for a new name (THEMEDARK-600).
    pub rename_box_field_border: ThemeColor,
    /// The outline of a check box in the box for a new name (THEMEDARK-600).
    pub rename_box_check_box_outline: ThemeColor,
    /// The fill of the place where a rename was started, before the first key (THEMEDARK-601).
    pub renamed_start: ThemeColor,
    /// The border of the place where a rename was started, before the first key (THEMEDARK-601).
    pub renamed_start_border: ThemeColor,
    /// The fill of the other places that a rename changes, before the first key (THEMEDARK-601).
    pub renamed_place: ThemeColor,
    /// The fill of the place where a rename was started, while the new name is typed (THEMEDARK-601).
    pub renamed_start_typing: ThemeColor,
    /// The fill of the other places that a rename changes, while the new name is typed (THEMEDARK-601).
    pub renamed_place_typing: ThemeColor,
    /// The name at the places that a rename changes (THEMEDARK-601).
    pub renamed_text: ThemeColor,
    /// The fill of these places while the new name is not valid (THEMEDARK-601).
    pub renamed_invalid: ThemeColor,
    /// The border of these places while the new name is not valid (THEMEDARK-601).
    pub renamed_invalid_border: ThemeColor,
    /// The dashed border of a place in conflict with the new name (THEMEDARK-601).
    pub renamed_conflict_border: ThemeColor,
    /// The 1 px border around a dialog (THEMEDARK-185).
    pub dialog_border: ThemeColor,
    /// The fill of a dialog's title bar (THEMEDARK-185).
    pub dialog_title_bar_fill: ThemeColor,
    /// The body of a dialog, below its title bar, and the fill of its list box (EDITOR-121).
    pub dialog_fill: ThemeColor,
    /// The 1 px border of a dialog's list box (EDITOR-121).
    pub dialog_list_border: ThemeColor,
    /// The fill of a line that only the left one of two versions has (FILECMD-043).
    pub comparison_removed_fill: ThemeColor,
    /// The fill of a line that only the right one of two versions has (FILECMD-043).
    pub comparison_added_fill: ThemeColor,
    /// The fill of a gap where the other one of two versions has a line (FILECMD-043).
    pub comparison_gap_fill: ThemeColor,
    /// The fill of a dialog button other than the default one (EDITOR-121).
    pub dialog_button_fill: ThemeColor,
    /// The fill of a dialog's default button, the one Enter presses (EDITOR-121).
    pub dialog_default_button_fill: ThemeColor,
    /// The 1 px border of a dialog's default button (EDITOR-121).
    pub dialog_default_button_border: ThemeColor,
    /// The fill of a button in the accent color, which has no border (BREAKPOINT-090).
    pub dialog_accent_button_fill: ThemeColor,
    /// The fill of a dialog button that does nothing now (THEMEDARK-185).
    pub dialog_disabled_button_fill: ThemeColor,
    /// The 1 px border of a dialog button that does nothing now (THEMEDARK-185).
    pub dialog_disabled_button_border: ThemeColor,
    /// The label of a dialog button that does nothing now (THEMEDARK-185).
    pub dialog_disabled_button_text: ThemeColor,
    /// The outline of a check box in a dialog (THEMEDARK-206).
    pub dialog_check_box_outline: ThemeColor,
    /// The mark of a check box in a dialog (THEMEDARK-206).
    pub dialog_check_box_mark: ThemeColor,
    /// The fill of a text box in a dialog (THEMEDARK-185).
    pub dialog_text_box_fill: ThemeColor,
    /// The 1 px border of a text box in a dialog that does not have the focus (THEMEDARK-185).
    pub dialog_text_box_border: ThemeColor,
    /// The 1 px border of a text box whose text is wrong, and the line below it that says why (THEMEDARK-302).
    pub wrong_field: ThemeColor,
    /// The 1 px outline of the control in a dialog that has the focus (THEMEDARK-245).
    pub focus_outline: ThemeColor,
    /// The 1 px border of the tree in the options window (THEMEDARK-241).
    pub options_tree_border: ThemeColor,
    /// The 1 px frame of a group on a page of the options window (THEMEDARK-242).
    pub options_group_border: ThemeColor,
    /// A link (THEMEDARK-177).
    pub link_text: ThemeColor,
    /// A link that cannot be used now (THEMEDARK-177).
    pub link_disabled_text: ThemeColor,
    /// The parts of a ring in the overview of a snapshot, the largest first (MEMPROF-066). The first two also show the used and the pinned memory of a part of
    /// the heap (MEMPROF-068).
    pub memory_profiler_chart: [ThemeColor; 5],
    /// The areas of the memory over the time in the Memory Profiler, from below: large and pinned objects, generation 2, 1 and 0, what was allocated since the
    /// last collection, and unmanaged memory (MEMPROF-021).
    pub memory_profiler_areas: [ThemeColor; 6],
    /// The line over the sum of these areas, and the line that says where the present is.
    pub memory_profiler_sum: ThemeColor,
    /// The marks of the garbage collections below these areas.
    pub memory_profiler_collection: ThemeColor,
    /// What lies over the time beside the selected stretch, which it darkens (MEMPROF-090).
    pub memory_profiler_cover: ThemeColor,
    /// The colors that the snapshots of a session have in turn (MEMPROF-019).
    pub memory_profiler_snapshots: [ThemeColor; 8],
    /// In the comparison of two snapshots what survived, what is new and what is dead (MEMPROF-046).
    pub memory_profiler_survival: [ThemeColor; 3],
    /// The rest of a ring, and the free memory of a part of the heap.
    pub memory_profiler_chart_rest: ThemeColor,
    /// The text of a control whose command is not implemented yet: a menu row's label, shortcut and submenu arrow, or
    /// a placeholder (THEMEDARK-108).
    pub not_implemented_text: ThemeColor,
    /// The translucent wash laid over the icon of a control whose command is not implemented yet, and over a
    /// drop-down arrow beside it (THEMEDARK-109).
    pub not_implemented_icon_wash: ThemeColor,
    /// The 1 px line between the two parts of a toolbar split button under the pointer (THEMEDARK-103).
    pub toolbar_split_button_divider: ThemeColor,
    /// The fill of a tooltip (THEMEDARK-105).
    pub tooltip_fill: ThemeColor,
    /// The 1 px border of a tooltip (THEMEDARK-105).
    pub tooltip_border: ThemeColor,
    /// The text of a tooltip (THEMEDARK-105).
    pub tooltip_text: ThemeColor,
    /// The fill of a tooltip when the user has chosen dark tooltips (THEMEDARK-340).
    pub tooltip_dark_fill: ThemeColor,
    /// The 1 px border of such a tooltip (THEMEDARK-340).
    pub tooltip_dark_border: ThemeColor,
    /// The text of such a tooltip (THEMEDARK-340).
    pub tooltip_dark_text: ThemeColor,
    /// The headings of a list with columns (THEMEDARK-215).
    pub column_heading_text: ThemeColor,
    /// The 1 px lines between and below those headings (THEMEDARK-215).
    pub column_heading_line: ThemeColor,
    /// The guide at the left of the rows that stand under a group in such a list (THEMEDARK-337).
    pub list_guide: ThemeColor,
    /// The line above the results of Find in Files while a search runs, but for the part that moves (FINDFILES-031).
    pub find_results_progress_rest: ThemeColor,
    /// The fill of a drop-down box in a toolbar (THEMEDARK-042).
    pub toolbar_box_fill: ThemeColor,
    /// Its fill under the pointer (THEMEDARK-200).
    pub toolbar_box_hover_fill: ThemeColor,
    /// Its 1 px border (THEMEDARK-042).
    pub toolbar_box_border: ThemeColor,
    /// The fill of an empty, disabled drop-down box in a toolbar (THEMEDARK-042).
    pub toolbar_box_empty_fill: ThemeColor,
    /// Its 1 px border (THEMEDARK-042).
    pub toolbar_box_empty_border: ThemeColor,
    /// The 1 px border all around a toolbar drop-down box whose list is open (THEMEDARK-201).
    pub toolbar_box_open_border: ThemeColor,
    /// The fill of a grid in a dialog (THEMEDARK-204).
    pub grid_fill: ThemeColor,
    /// The border of a grid in a dialog (THEMEDARK-204).
    pub grid_border: ThemeColor,
    /// The lines between the rows and columns of a grid in a dialog (THEMEDARK-204).
    pub grid_line: ThemeColor,
    /// The fill of a grid's heading row (THEMEDARK-204).
    pub grid_heading_fill: ThemeColor,
    /// The text of a grid's heading row (THEMEDARK-204).
    pub grid_heading_text: ThemeColor,
    /// The text of a grid's cells (THEMEDARK-204).
    pub grid_cell_text: ThemeColor,
    /// The outline and mark of a disabled check box in a dialog (THEMEDARK-206).
    pub dialog_check_box_disabled: ThemeColor,
    /// The fill of the Output window's text area (THEMEDARK-210).
    pub output_fill: ThemeColor,
    /// Its text while lines are not colored by their kind (THEMEDARK-210).
    pub output_text: ThemeColor,
    /// The fill of the line whose place was opened last (THEMEDARK-212).
    pub output_opened_line_fill: ThemeColor,
    /// The 1 px border of that line (THEMEDARK-212).
    pub output_opened_line_border: ThemeColor,
    /// A line of the output that says what a build does (THEMEDARK-220).
    pub output_build_message: ThemeColor,
    /// A line that nothing gives another kind (THEMEDARK-220).
    pub output_build_text: ThemeColor,
    /// A line of an error (THEMEDARK-220).
    pub output_error: ThemeColor,
    /// A line of a warning (THEMEDARK-220).
    pub output_warning: ThemeColor,
    /// A line of a message (THEMEDARK-220).
    pub output_information: ThemeColor,
    /// A line of the kind Custom 1 (THEMEDARK-220).
    pub output_first_custom: ThemeColor,
    /// A line of the kind Custom 2 (THEMEDARK-220).
    pub output_second_custom: ThemeColor,
    /// A line of the kind Custom 3 (THEMEDARK-220).
    pub output_third_custom: ThemeColor,
    /// A line of the kind Custom 4 (THEMEDARK-220).
    pub output_fourth_custom: ThemeColor,
    /// A time stamp in the output (THEMEDARK-221).
    pub output_time_stamp: ThemeColor,
    /// The name of a file in find results (THEMEDARK-222).
    pub find_result_file_name: ThemeColor,
    /// The text that was found in find results (THEMEDARK-222).
    pub find_result_found_text: ThemeColor,
    /// The 1 px border of the boxes of the Git windows: the message box, the trees of the Git Changes and Git
    /// Repository windows and the filter boxes for branches (THEMEDARK-160).
    pub git_box_border: ThemeColor,
    /// The fill of the message box and the filter boxes of the Git windows (THEMEDARK-160).
    pub git_box_fill: ThemeColor,
    /// The 1 px line inside the message box of the Git Changes window, above the "#" strip (THEMEDARK-160).
    pub git_message_box_line: ThemeColor,
    /// The placeholder text in the boxes of the Git windows (THEMEDARK-161).
    pub git_box_placeholder: ThemeColor,
    /// The text typed into the boxes of the Git windows (THEMEDARK-161).
    pub git_box_text: ThemeColor,
    /// The fill of a button with a label in the Git windows, such as Commit or New Branch (THEMEDARK-162).
    pub git_button_fill: ThemeColor,
    /// The 1 px border and the divider of a button with a label in the Git windows (THEMEDARK-162).
    pub git_button_border: ThemeColor,
    /// The label and the arrow of a button with a label in the Git windows (THEMEDARK-162).
    pub git_button_text: ThemeColor,
    /// The fill of a button with a label in the Git windows that does nothing now (THEMEDARK-162).
    pub git_button_disabled_fill: ThemeColor,
    /// The border of a button with a label in the Git windows that does nothing now (THEMEDARK-162).
    pub git_button_disabled_border: ThemeColor,
    /// The fill of the branch box of the Git Changes window (THEMEDARK-163).
    pub git_branch_box_fill: ThemeColor,
    /// The 1 px border and the divider of the branch box (THEMEDARK-163).
    pub git_branch_box_border: ThemeColor,
    /// The name and the arrow of the branch box (THEMEDARK-163).
    pub git_branch_box_text: ThemeColor,
    /// The fill of the branch box while its picker is open (THEMEDARK-163).
    pub git_branch_box_open_fill: ThemeColor,
    /// The operation glyphs of the Git windows (Fetch, Pull, Push, Sync, "...") and the plus and minus (THEMEDARK-164).
    pub git_operation_glyph: ThemeColor,
    /// An operation glyph on a highlighted row (THEMEDARK-164).
    pub git_operation_glyph_highlighted: ThemeColor,
    /// An operation glyph that cannot be used now (THEMEDARK-164, THEMEDARK-043).
    pub git_operation_glyph_disabled: ThemeColor,
    /// The name of a section of the Git Changes window (THEMEDARK-165).
    pub git_section_name: ThemeColor,
    /// The outgoing and incoming numbers below the branch box (THEMEDARK-165).
    pub git_commits_text: ThemeColor,
    /// The link under the branch box and its underline (THEMEDARK-165).
    pub git_commits_link: ThemeColor,
    /// The text of an empty section of the Git Changes window (THEMEDARK-165).
    pub git_empty_section_text: ThemeColor,
    /// A file name and the letter at the right of a row in the trees of changes (THEMEDARK-166).
    pub git_tree_file_text: ThemeColor,
    /// A folder row, the repository row and a deleted file in the trees of changes (THEMEDARK-166).
    pub git_tree_dim_text: ThemeColor,
    /// The fill of a tree row of changes under the pointer (THEMEDARK-167).
    pub git_tree_row_hover_fill: ThemeColor,
    /// The fill of a header button of the Git Changes window under the pointer (THEMEDARK-168).
    pub git_header_button_hover_fill: ThemeColor,
    /// The 1 px border of a header button of the Git Changes window under the pointer (THEMEDARK-168).
    pub git_header_button_hover_border: ThemeColor,
    /// The glyph of a header button of the Git Changes window under the pointer (THEMEDARK-168).
    pub git_header_button_hover_glyph: ThemeColor,
    /// The 1 px outline of the Amend check box, not ticked (THEMEDARK-169).
    pub git_amend_box_outline: ThemeColor,
    /// The label of the Amend check box (THEMEDARK-169).
    pub git_amend_label: ThemeColor,
    /// The 1 px line along the top of a section's header while the pointer is on the header (THEMEDARK-170).
    pub git_section_hover_line: ThemeColor,
    /// The fill of the message bar of the Git Changes window (THEMEDARK-184).
    pub git_message_bar_fill: ThemeColor,
    /// The text of the message bar of the Git Changes window (THEMEDARK-184).
    pub git_message_bar_text: ThemeColor,
    /// The fill of the branch picker (THEMEDARK-172).
    pub git_branch_picker_fill: ThemeColor,
    /// The 1 px border of the branch picker (THEMEDARK-172).
    pub git_branch_picker_border: ThemeColor,
    /// The 1 px line across the branch picker above its list (THEMEDARK-172).
    pub git_branch_picker_list_line: ThemeColor,
    /// The labels of the tabs of the branch picker (THEMEDARK-172).
    pub git_branch_picker_tab_text: ThemeColor,
    /// The names of the branches in the branch picker (THEMEDARK-172).
    pub git_branch_picker_branch_text: ThemeColor,
    /// The label of a tab of the branch picker under the pointer (THEMEDARK-172).
    pub git_branch_picker_tab_hover_text: ThemeColor,
    /// The 2 px line under the selected tab of the branch picker (THEMEDARK-172).
    pub git_branch_picker_tab_line: ThemeColor,
    /// The fill of the highlighted row of the branch picker (THEMEDARK-172).
    pub git_branch_picker_row_fill: ThemeColor,
    /// The 1 px border of the highlighted row of the branch picker (THEMEDARK-172, THEMEDARK-048).
    pub git_branch_picker_row_border: ThemeColor,
    /// The light parts of the branch glyph (THEMEDARK-173).
    pub git_branch_glyph: ThemeColor,
    /// The darker parts of the branch glyph (THEMEDARK-173).
    pub git_branch_glyph_dark: ThemeColor,
    /// The blue badge of a branch on a server on the tool window background (THEMEDARK-173).
    pub git_branch_badge_remote: ThemeColor,
    /// The blue badge of a branch on a server on the menu fill (THEMEDARK-173).
    pub git_branch_badge_remote_menu: ThemeColor,
    /// The green badge of a branch that follows one on a server (THEMEDARK-173).
    pub git_branch_badge_following: ThemeColor,
    /// The accent of the glyphs that stand for Git as a whole, on the menu fill (THEMEDARK-175).
    pub git_accent_on_menu: ThemeColor,
    /// The accent of the glyphs that stand for Git as a whole, on the tool window background (THEMEDARK-175).
    pub git_accent_on_tool_window: ThemeColor,
    /// The divider between the parts of the Git Repository window (THEMEDARK-176).
    pub git_history_divider: ThemeColor,
    /// The fill of the bands of the Git Repository window's history (THEMEDARK-176).
    pub git_history_band: ThemeColor,
    /// The 1 px line above the column headings of the Git Repository window's history (THEMEDARK-176).
    pub git_history_heading_line: ThemeColor,
    /// The column headings of the Git Repository window's history (THEMEDARK-176).
    pub git_history_heading_text: ThemeColor,
    /// The names of the bands of the Git Repository window's history (THEMEDARK-176).
    pub git_history_band_name: ThemeColor,
    /// The branches and folders of the Git Repository window's tree (THEMEDARK-176).
    pub git_history_tree_text: ThemeColor,
    /// The branch name behind the repository in the Git Repository window's tree (THEMEDARK-176).
    pub git_history_tree_dim_text: ThemeColor,
    /// The line between two links (THEMEDARK-177).
    pub git_history_link_separator: ThemeColor,
    /// The first line of the history graph and its rings (THEMEDARK-178).
    pub git_graph_first_line: ThemeColor,
    /// The selected commit and its part of the line in the history graph (THEMEDARK-178).
    pub git_graph_selected: ThemeColor,
    /// The violet line of the history graph; the color was not captured, only named in published screenshots (THEMEDARK-178).
    pub git_graph_violet_line: ThemeColor,
    /// The green line of the history graph; the color was not captured, only named in published screenshots (THEMEDARK-178).
    pub git_graph_green_line: ThemeColor,
    /// The orange line of the history graph; the color was not captured, only named in published screenshots (THEMEDARK-178).
    pub git_graph_orange_line: ThemeColor,
    /// The text and glyph of a label in the history (THEMEDARK-179).
    pub git_label_text: ThemeColor,
    /// The fill of a label of a branch or tag that is not the selected one (GITHISTORY-033).
    pub git_label_muted_fill: ThemeColor,
    /// The dark fill of a label of a branch of the server (GITHISTORY-033).
    pub git_label_remote_fill: ThemeColor,
    /// The message of a commit row in the history (THEMEDARK-180).
    pub git_history_message_text: ThemeColor,
    /// The author, date and id of a commit row in the history (THEMEDARK-180).
    pub git_history_meta_text: ThemeColor,
    /// The arrow of an outgoing commit in the history (THEMEDARK-180).
    pub git_history_outgoing_arrow: ThemeColor,
    /// The fill of the selected row of the history (THEMEDARK-180).
    pub git_history_selected_fill: ThemeColor,
    /// The blue strokes of the toolbar of the Git Repository window: Refresh and the arrows (THEMEDARK-181).
    pub git_history_toolbar_blue: ThemeColor,
    /// The light strokes of the toolbar of the Git Repository window (THEMEDARK-181).
    pub git_history_toolbar_stroke: ThemeColor,
    /// The dim strokes of the toolbar of the Git Repository window (THEMEDARK-181).
    pub git_history_toolbar_dim_stroke: ThemeColor,
    /// A stroke of the toolbar of the Git Repository window that cannot be used now (THEMEDARK-181).
    pub git_history_toolbar_disabled: ThemeColor,
    /// The fill of the Filter History box (THEMEDARK-183).
    pub git_filter_history_fill: ThemeColor,
    /// The border of the Filter History box (THEMEDARK-183).
    pub git_filter_history_border: ThemeColor,
    /// The text, magnifier and arrow of the Filter History box (THEMEDARK-183).
    pub git_filter_history_text: ThemeColor,
    /// The navigation bar's background (THEMEDARK-062).
    pub navigation_bar_background: ThemeColor,
    /// A closed navigation bar box's fill (THEMEDARK-062).
    pub navigation_box_fill: ThemeColor,
    /// The text of a navigation bar box (THEMEDARK-062).
    pub navigation_box_text: ThemeColor,
    /// The arrow of a navigation bar box (THEMEDARK-062).
    pub navigation_box_arrow: ThemeColor,
    /// An open or focused navigation bar box's fill (THEMEDARK-335).
    pub navigation_box_open_fill: ThemeColor,
    /// The border of an open navigation bar box (THEMEDARK-335).
    pub navigation_box_open_border: ThemeColor,
    /// The navigation bar list's fill (THEMEDARK-335).
    pub navigation_list_fill: ThemeColor,
    /// The navigation bar list's border (THEMEDARK-335).
    pub navigation_list_border: ThemeColor,
    /// The text of a navigation bar list row at rest (THEMEDARK-335).
    pub navigation_list_text: ThemeColor,
    /// The fill of a highlighted navigation bar list row (THEMEDARK-335).
    pub navigation_list_highlight_fill: ThemeColor,
    /// The border of a highlighted navigation bar list row (THEMEDARK-335).
    pub navigation_list_highlight_border: ThemeColor,
    /// The text of a highlighted navigation bar list row (THEMEDARK-335).
    pub navigation_list_highlight_text: ThemeColor,
    /// The arrows of a navigation bar list's scroll bar (THEMEDARK-335, THEMEDARK-017).
    pub navigation_scroll_arrow: ThemeColor,
    /// The background of an editor embedded between the lines of another (THEMEDARK-400).
    pub embedded_editor_surface: ThemeColor,
    /// The lines that close an embedded editor at the top and at the bottom (THEMEDARK-401).
    pub embedded_editor_frame: ThemeColor,
    /// The line below the sticky lines at the top of an editor (THEMEDARK-560).
    pub sticky_lines_border: ThemeColor,
    /// The fill of the file tab of the peek view (THEMEDARK-402).
    pub peek_tab_fill: ThemeColor,
    /// The text of the file tab of the peek view (THEMEDARK-402).
    pub peek_tab_text: ThemeColor,
    /// The ring of a dot of the peek view whose definition is not the one shown (THEMEDARK-403).
    pub peek_dot: ThemeColor,
    /// The dot of the definition that the peek view shows (THEMEDARK-403).
    pub peek_current_dot: ThemeColor,
    /// The bar beside the lines of the peeked definition (THEMEDARK-404).
    pub peek_definition_bar: ThemeColor,
    /// The status bar's fill during a debugging session (THEMEDARK-308).
    pub status_bar_debugging_fill: ThemeColor,
    /// The fill behind the statement that a paused program runs next (THEMEDARK-312).
    pub next_statement_fill: ThemeColor,
    /// The fill behind that statement when it is of another program or thread than the one shown before (THEMEDARK-723).
    pub next_statement_elsewhere_fill: ThemeColor,
    /// The text of the statement that a paused program runs next (THEMEDARK-312).
    pub next_statement_text: ThemeColor,
    /// The fill behind the call of each other frame on the stack of a paused program (THEMEDARK-312).
    pub other_call_fill: ThemeColor,
    /// The fill behind the call of the current frame, when that is not the newest one (THEMEDARK-720).
    pub current_call_fill: ThemeColor,
    /// The text of that call (THEMEDARK-720).
    pub current_call_text: ThemeColor,
    /// The fill behind a statement with a breakpoint (THEMEDARK-309).
    pub breakpoint_fill: ThemeColor,
    /// The text of a statement with a breakpoint (THEMEDARK-309).
    pub breakpoint_text: ThemeColor,
    /// The fill behind a statement with a breakpoint in the line of the caret (THEMEDARK-309).
    pub breakpoint_caret_fill: ThemeColor,
    /// The border of a statement with a breakpoint in the line of the caret (THEMEDARK-611).
    pub breakpoint_caret_border: ThemeColor,
    /// What is behind a statement whose breakpoint stops nothing, and behind every statement when they are not highlighted: nothing (BREAKPOINT-057).
    pub breakpoint_no_fill: ThemeColor,
    /// The border of a statement whose breakpoint is disabled or not bound (THEMEDARK-611).
    pub breakpoint_disabled_border: ThemeColor,
    /// The mark of a breakpoint in the scroll bar (THEMEDARK-611).
    pub breakpoint_scroll_bar: ThemeColor,
    /// The mark of a bookmark in the scroll bar (THEMEDARK-810).
    pub bookmark_scroll_bar: ThemeColor,
    /// The fill of the box Breakpoint Settings while it has the keyboard (THEMEDARK-310).
    pub breakpoint_box_focused_fill: ThemeColor,
    /// The fill of that box while it does not have the keyboard (THEMEDARK-310).
    pub breakpoint_box_fill: ThemeColor,
    /// What stands behind a line of code without being part of it, such as the time of the last step (THEMEDARK-620).
    pub line_note_text: ThemeColor,
    /// The fill of the window of a note in the text, such as the exception window (THEMEDARK-760).
    pub note_window_fill: ThemeColor,
    /// The border of that window and of its tip (THEMEDARK-760).
    pub note_window_border: ThemeColor,
    /// The text of a faded cell in a list with columns, such as a test that is not run (THEMEDARK-420).
    pub list_faded_text: ThemeColor,
    /// The text of a cell that warns, such as the duration of a slow test (THEMEDARK-421).
    pub list_warning_text: ThemeColor,
    /// The value of a variable that has changed since the last pause of the debugged program (THEMEDARK-311, THEMEDARK-701).
    pub changed_value_text: ThemeColor,
    /// The frame around the selected tab of a tab strip inside a tool window (THEMEDARK-501).
    pub tool_window_tab_frame: ThemeColor,
    /// The border of a graph and the lines around the ruler of Diagnostic Tools (THEMEDARK-730, THEMEDARK-733).
    pub diagnostic_line: ThemeColor,
    /// The marks of that ruler (THEMEDARK-730).
    pub diagnostic_ruler_mark: ThemeColor,
    /// The handles at the ends of the selected time (THEMEDARK-731).
    pub diagnostic_handle: ThemeColor,
    /// What covers the time that is not selected (THEMEDARK-732).
    pub diagnostic_cover: ThemeColor,
    /// A grid line of a graph (THEMEDARK-733).
    pub diagnostic_grid: ThemeColor,
    /// A grid line where it lies over the filled area of a graph (THEMEDARK-733).
    pub diagnostic_grid_over_area: ThemeColor,
    /// The filled area of a graph (THEMEDARK-734).
    pub diagnostic_area: ThemeColor,
    /// The line of a graph and its dots (THEMEDARK-734).
    pub diagnostic_graph: ThemeColor,
    /// The mark of a garbage collection (THEMEDARK-735).
    pub diagnostic_collection: ThemeColor,
    /// The bar of a stretch that the program ran (THEMEDARK-736).
    pub diagnostic_bar: ThemeColor,
    /// The edge of a bar that Break All ended (THEMEDARK-737).
    pub diagnostic_break_all: ThemeColor,
    /// The edge of a bar that a step ended (THEMEDARK-737).
    pub diagnostic_step: ThemeColor,
    /// The edge of a bar that a breakpoint or an exception ended (THEMEDARK-737).
    pub diagnostic_breakpoint: ThemeColor,
    /// The upright line under the pointer in a graph (THEMEDARK-738).
    pub diagnostic_pointer_line: ThemeColor,
    /// The splitter between the graphs and the tabs (THEMEDARK-739).
    pub diagnostic_splitter: ThemeColor,
    /// The fill of the search box of the page with the properties of a project (PROJPROP-002).
    pub project_properties_search_fill: ThemeColor,
    /// The background of the row in the navigation that was clicked last.
    pub project_properties_chosen_section_fill: ThemeColor,
    /// The lines below the headings and between the sections.
    pub project_properties_line: ThemeColor,
    /// The fill of the lists and text boxes.
    pub project_properties_box_fill: ThemeColor,
    /// Their border, and that of the search box.
    pub project_properties_box_border: ThemeColor,
    /// The bar beside a row that the project file sets.
    pub project_properties_set_bar: ThemeColor,
    /// The bar beside what an expression comes to.
    pub project_properties_result_bar: ThemeColor,
    /// The background of the row under the pointer, and of the one with the focus.
    pub project_properties_row_hover_fill: ThemeColor,
    /// The lines between the parts of a NuGet window (THEMEDARK-800).
    pub packages_line: ThemeColor,
    /// The selected row of its list and the one under the pointer (THEMEDARK-800).
    pub packages_row_fill: ThemeColor,
    /// The badge with the number of updates (THEMEDARK-800).
    pub packages_badge_fill: ThemeColor,
    /// The number in that badge (THEMEDARK-800).
    pub packages_badge_text: ThemeColor,
    /// The ground of code in the README of a package (THEMEDARK-801).
    pub packages_code_fill: ThemeColor,
    /// What lies over a NuGet window while packages are changed (THEMEDARK-802).
    pub packages_cover: ThemeColor,
}
