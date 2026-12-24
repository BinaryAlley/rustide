//! Unit tests for [`EditorFrame`].

use std::fmt::Write as _;

use rustide_editor::{
    BraceStructureProvider, DisplayRow, EditorModel, EditorSettings, InvisibleCharacters, Selection, Selections, StructureProvider, TypingMode, ZoomLevel,
};
use rustide_text::{ByteOffset, LineEnding, LineIndex};
use rustide_theme::Theme;

use crate::{
    editor_frame::{EditorFrame, Viewport, is_selected_at, shown_cell},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
};

/// The text the tests show: a class with a method, and a call whose arguments span lines.
const TEXT: &str = "class A\n{\n    void B()\n    {\n        C(1,\n          2);\n    }\n}\n";

/// Returns a model of `text` with its regions found.
fn model(text: &str) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let snapshot = model.snapshot();
    model.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
    model
}

/// Returns a model of `text` with its regions found, in which the characters that turn the direction of text have placeholders.
fn model_with_placeholders(text: &str) -> EditorModel {
    let mut model = model(text);
    model.show_invisible_characters(InvisibleCharacters { should_show_bidirectional_controls: true, ..InvisibleCharacters::default() });
    model
}

/// Returns the geometry of `model` at 100% with 8 px characters.
fn geometry(model: &EditorModel) -> EditorGeometry {
    EditorGeometry::new(&Theme::dark().metrics, model.settings(), ZoomLevel::NORMAL, 8.0, model.snapshot().line_count(), InheritanceMarginPlace::Hidden)
}

/// Returns a viewport scrolled to `scroll_top` rows, 800 by 600 pixels.
const fn viewport(scroll_top: f32) -> Viewport {
    Viewport { scroll_top, scroll_left: 0.0, width: 800.0, height: 600.0 }
}

#[test]
fn build_when_the_text_fits_should_show_every_line_numbered_from_one() {
    // Arrange
    let editor = model(TEXT);

    // Act
    let frame = EditorFrame::build(&editor, &geometry(&editor), viewport(0.0));

    // Assert
    let numbers: Vec<usize> = frame.rows.iter().map(|row| row.number).collect();
    assert_eq!(numbers, (1..=9).collect::<Vec<_>>(), "EDITOR-004");
    assert!(frame.rows.windows(2).all(|pair| pair.first().map(|row| row.top) < pair.last().map(|row| row.top)));
    assert_eq!(frame.rows.get(2).map(|row| row.text.as_str()), Some("    void B()"));
}

#[test]
fn build_when_a_region_is_collapsed_should_skip_its_numbers_and_show_a_box() {
    // Arrange
    let mut editor = model(TEXT);
    editor.toggle_outlining_at_line(LineIndex::new(2));

    // Act
    let frame = EditorFrame::build(&editor, &geometry(&editor), viewport(0.0));

    // Assert
    let numbers: Vec<usize> = frame.rows.iter().map(|row| row.number).collect();
    assert_eq!(numbers, [1, 2, 3, 8, 9], "EDITOR-006");
    let header = frame.rows.get(2).expect("the header row is shown");
    let collapsed_box = header.collapsed_box.as_ref().expect("EDITOR-016: the collapsed row has a box");
    assert!(collapsed_box.rectangle.left > header.text_left);
    assert!(frame.outlines.iter().any(|outline| outline.is_collapsed));
}

#[test]
fn build_when_nothing_is_selected_should_mark_the_caret_line_and_otherwise_fill_the_selection() {
    // Arrange
    let mut editor = model(TEXT);
    let empty = EditorFrame::build(&editor, &geometry(&editor), viewport(0.0));
    editor.set_selection(Selection::new(ByteOffset::new(2), ByteOffset::new(12)));

    // Act
    let selected = EditorFrame::build(&editor, &geometry(&editor), viewport(0.0));

    // Assert
    assert_eq!(empty.caret_line_top, Some(0.0), "EDITOR-032");
    assert_eq!(empty.selection, []);
    assert_eq!(selected.caret_line_top, None, "EDITOR-033");
    assert_eq!(selected.selection.len(), 3, "EDITOR-034: one fill per selected row");
    assert!(selected.selection.iter().all(|fill| fill.width > 0.0));
    assert_eq!(selected.carets.len(), 1, "EDITOR-031");
}

#[test]
fn build_when_blocks_and_lists_span_lines_should_draw_their_guides_at_their_indentation() {
    // Arrange
    let editor = model(TEXT);
    let layout = geometry(&editor);

    // Act
    let frame = EditorFrame::build(&editor, &layout, viewport(0.0));

    // Assert
    let mut lefts: Vec<f32> = frame.guides.iter().map(|guide| guide.left).collect();
    lefts.sort_by(f32::total_cmp);
    assert_eq!(lefts.len(), 3, "the class, the method and the argument list (EDITOR-020)");
    assert!(lefts.windows(2).all(|pair| pair.first() < pair.last()), "EDITOR-021: nested guides sit further right");
    assert!(lefts.first().is_some_and(|left| *left >= layout.text_left));
    assert!(frame.guides.iter().all(|guide| guide.bottom > guide.top));
}

#[test]
fn build_when_scrolled_should_start_at_the_first_visible_row_and_clip_columns() {
    // Arrange
    let mut text = String::new();
    for line in 0..200 {
        writeln!(text, "\tline {line}").expect("writing to a string cannot fail");
    }
    let editor = model(&text);

    // Act
    let frame = EditorFrame::build(&editor, &geometry(&editor), Viewport { scroll_top: 50.0, scroll_left: 2.0, width: 800.0, height: 170.0 });
    let past_end = EditorFrame::build(&editor, &geometry(&editor), viewport(5_000.0));

    // Assert
    assert_eq!(frame.rows.first().map(|row| row.number), Some(51));
    assert!(frame.rows.len() < 20, "only the visible rows are worked out");
    assert_eq!(frame.rows.first().map(|row| row.text.as_str()), Some("  line 50"), "the tab's last two columns stay");
    assert_eq!(past_end.rows, []);
}

#[test]
fn build_when_lines_hold_control_characters_should_show_a_replacement_mark() {
    // Arrange
    let editor = model("a\u{1}b");

    // Act
    let frame = EditorFrame::build(&editor, &geometry(&editor), viewport(0.0));

    // Assert
    assert_eq!(frame.rows.first().map(|row| row.text.as_str()), Some("a\u{fffd}b"));
}

#[test]
fn build_when_guides_and_outlining_are_off_should_draw_neither() {
    // Arrange
    let mut editor = model(TEXT);
    editor.stop_outlining();
    let settings = EditorSettings { should_show_structure_guides: false, ..*editor.settings() };
    let mut quiet = EditorModel::new(TEXT, LineEnding::LineFeed, settings);
    let snapshot = quiet.snapshot();
    quiet.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
    quiet.stop_outlining();

    // Act
    let frame = EditorFrame::build(&quiet, &geometry(&quiet), viewport(0.0));

    // Assert
    assert_eq!(frame.guides, []);
    assert!(frame.outlines.is_empty(), "EDITOR-076");
}

#[test]
fn build_when_a_method_has_a_multi_line_parameter_list_should_put_its_body_guide_at_the_method_column() {
    // Arrange
    let editor = model("class A\n{\n    void B(\n        int first,\n        int second)\n    {\n        Go();\n    }\n}\n");
    let layout = geometry(&editor);

    // Act
    let frame = EditorFrame::build(&editor, &layout, viewport(0.0));

    // Assert
    let method_column = (layout.x_of_column(4.0, 0.0) + layout.character_width / 3.0).round();
    let at_method_column = frame.guides.iter().filter(|guide| (guide.left - method_column).abs() < 0.5).count();
    assert_eq!(at_method_column, 2, "EDITOR-021, EDITOR-022: the parameter list's guide and the body's guide: {:?}", frame.guides);
}

#[test]
fn build_when_text_reaches_a_guide_column_should_leave_the_guide_out_on_that_row() {
    // Arrange
    let editor = model("void B()\n{\n    one();\n// note\n    two();\n}\n");
    let layout = geometry(&editor);

    // Act
    let frame = EditorFrame::build(&editor, &layout, viewport(0.0));

    // Assert
    let comment_top = layout.y_of_row(DisplayRow::new(3), 0.0);
    assert_eq!(frame.guides.len(), 2, "EDITOR-087: the guide stops above the comment and goes on below it: {:?}", frame.guides);
    assert!(frame.guides.iter().all(|guide| guide.bottom <= comment_top || guide.top > comment_top));
    assert!(frame.guides.iter().all(|guide| guide.pattern_top <= guide.top), "EDITOR-023: one dash pattern for the whole guide");
}

#[test]
fn build_when_a_named_region_is_collapsed_should_show_its_name_in_the_box_alone() {
    // Arrange
    let mut editor = model("    #region Fields of the shelf\nint a;\n    #endregion\n#region\nint b;\n#endregion\n");
    editor.toggle_outlining_at_line(LineIndex::new(0));
    editor.toggle_outlining_at_line(LineIndex::new(3));

    // Act
    let frame = EditorFrame::build(&editor, &geometry(&editor), viewport(0.0));

    // Assert
    let boxes: Vec<(&str, &str)> =
        frame.rows.iter().filter_map(|row| row.collapsed_box.as_ref().map(|collapsed| (row.text.as_str(), collapsed.text.as_str()))).collect();
    assert_eq!(boxes, [("", "Fields of the shelf"), ("", "#region")], "EDITOR-089");
}

#[test]
fn build_when_there_are_several_carets_should_draw_each_caret_and_selection() {
    // Arrange
    let mut editor = model(TEXT);
    let carets = [Selection::caret(ByteOffset::new(2)), Selection::new(ByteOffset::new(14), ByteOffset::new(18)), Selection::caret(ByteOffset::new(20))];
    editor.set_selections(&Selections::from_selections(carets, 0));

    // Act
    let frame = EditorFrame::build(&editor, &geometry(&editor), viewport(0.0));

    // Assert
    assert_eq!(frame.carets.len(), 3, "EDITOR-096: every caret is drawn");
    assert_eq!(frame.selection.len(), 1, "EDITOR-034: only the non-empty selection is filled");
    let tops: Vec<f32> = frame.carets.iter().map(|(_, top)| *top).collect();
    assert!(tops.first() < tops.get(1), "the first caret is on the first row");
    assert_eq!(tops.get(1), tops.get(2), "two carets share the third row");
}

#[test]
fn build_when_column_carets_pass_a_shorter_line_should_draw_them_in_one_column_without_a_caret_line_box() {
    // Arrange
    let mut editor = model("abcdef\n\nabcdef\n");
    editor.select_column_rectangle((LineIndex::new(0), 2), (LineIndex::new(2), 5));

    // Act
    let frame = EditorFrame::build(&editor, &geometry(&editor), viewport(0.0));

    // Assert
    let lefts: Vec<f32> = frame.carets.iter().map(|(left, _)| *left).collect();
    assert_eq!(lefts.len(), 3, "EDITOR-117: a caret on every line");
    assert!(lefts.windows(2).all(|pair| pair.first() == pair.last()), "EDITOR-116: the empty line's caret stands in the same column");
    assert_eq!(frame.selection.len(), 3, "EDITOR-104: the rectangle is filled on the empty line too");
    assert!(frame.selection.windows(2).all(|pair| pair.first().map(|fill| (fill.left, fill.width)) == pair.last().map(|fill| (fill.left, fill.width))));
    assert_eq!(frame.caret_line_top, None, "EDITOR-117: no caret line box with several carets");
}

/// Covers TEXTDRAG-001: a selected line break counts as selected text, and beside the selection nothing does.
#[test]
fn is_selected_at_when_lines_are_selected_should_tell_the_selected_characters_from_the_others() {
    // Arrange
    let mut editor = model("ab\n\tcd\nef");
    editor.set_selection(Selection::new(ByteOffset::new(1), ByteOffset::new(6)));
    let cases = [
        ("before the selection", 0, 0, false),
        ("the first selected character", 0, 1, true),
        ("the selected line break", 0, 2, true),
        ("behind the line break", 0, 3, false),
        ("in a tab", 1, 3, true),
        ("the last selected character", 1, 5, true),
        ("behind the selection", 1, 6, false),
        ("another line", 2, 0, false),
        ("a line that is not there", 9, 0, false),
    ];

    for (case, line, column, expected) in cases {
        // Act
        let is_selected = is_selected_at(&editor, (LineIndex::new(line), column));

        // Assert
        assert_eq!(is_selected, expected, "case: {case}");
    }
}

/// Covers TEXTDRAG-001: of a rectangle, the columns past the end of a short line are selected too.
#[test]
fn is_selected_at_when_a_rectangle_is_selected_should_count_its_columns_past_the_line_end() {
    // Arrange
    let mut editor = model("abcdef\nab\nabcdef");
    editor.select_column_rectangle((LineIndex::new(0), 1), (LineIndex::new(2), 4));

    // Act
    let is_selected = [0, 1, 3, 4].map(|column| is_selected_at(&editor, (LineIndex::new(1), column)));

    // Assert
    assert_eq!(is_selected, [false, true, true, false]);
}

/// Covers TEXTDRAG-001 and TEXTDRAG-025: the box of a collapsed region is selected with the text that it stands for.
#[test]
fn is_selected_at_when_hidden_text_is_selected_should_count_the_box_that_stands_for_it() {
    // Arrange
    let mut editor = model("a {\n  b\n}\nc\n");
    editor.toggle_outlining_at_line(LineIndex::new(0));
    editor.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(9)));

    // Act
    let is_selected = [0, 4, 6, 7].map(|column| is_selected_at(&editor, (LineIndex::new(0), column)));

    // Assert
    assert_eq!(is_selected, [true, true, true, false], "the box takes the columns 4 to 6");
}

/// Covers INVISCHAR-031 and OVERWRITE-020: while typing overwrites, the caret behind a placeholder stands where the character is drawn, and one that would
/// replace the placeholder covers all of it.
#[test]
fn build_when_typing_overwrites_beside_a_placeholder_should_cover_the_character_where_it_is_drawn() {
    for (case, offset, column, width) in [("the placeholder", 1, 1, 6.0), ("the character behind it", 4, 7, 1.0)] {
        // Arrange: the placeholder takes the columns 1 to 7.
        let mut editor = model_with_placeholders("a\u{202e}b");
        editor.set_typing_mode(TypingMode::Overwriting);
        editor.set_selection(Selection::caret(ByteOffset::new(offset)));
        let geometry = geometry(&editor);

        // Act
        let frame = EditorFrame::build(&editor, &geometry, viewport(0.0));

        // Assert
        let carets: Vec<(f32, f32)> = frame.wide_carets.iter().map(|caret| (caret.left, caret.width)).collect();
        assert_eq!(carets, [(geometry.x_of_column(rustide_editor::to_float(column), 0.0), width * geometry.character_width)], "case: {case}");
    }
}

/// Covers INVISCHAR-031 and EDITOR-031: the thin caret behind a placeholder stands where the text behind it is drawn.
#[test]
fn build_when_the_caret_is_behind_a_placeholder_should_draw_it_where_the_text_goes_on() {
    // Arrange
    let mut editor = model_with_placeholders("a\u{202e}b");
    editor.set_selection(Selection::caret(ByteOffset::new(4)));
    let geometry = geometry(&editor);

    // Act
    let frame = EditorFrame::build(&editor, &geometry, viewport(0.0));

    // Assert
    let lefts: Vec<f32> = frame.carets.iter().map(|(left, _)| *left).collect();
    assert_eq!(lefts, [geometry.x_of_column(7.0, 0.0)]);
}

/// Covers INVISCHAR-031 and TEXTDRAG-001: selected text behind a placeholder is taken where it is drawn, and a selected placeholder at each of its letters.
#[test]
fn is_selected_at_when_a_placeholder_is_in_the_line_should_go_by_what_is_drawn() {
    for (case, start, end, expected) in [("the text behind it", 4, 5, vec![7]), ("the placeholder", 1, 4, vec![1, 2, 3, 4, 5, 6])] {
        // Arrange
        let mut editor = model_with_placeholders("a\u{202e}bc");
        editor.set_selection(Selection::new(ByteOffset::new(start), ByteOffset::new(end)));

        // Act
        let selected: Vec<usize> = (0..12).filter(|column| is_selected_at(&editor, (LineIndex::new(0), *column))).collect();

        // Assert
        assert_eq!(selected, expected, "case: {case}");
    }
}

/// Covers INVISCHAR-031 and TEXTDRAG-010: a place behind a placeholder is shown where it is drawn, and hidden text at the end of its box behind one.
#[test]
fn shown_cell_when_a_placeholder_is_in_the_line_should_go_by_what_is_drawn() {
    // Arrange: the first line is drawn in 9 columns, and its box begins one column further.
    let mut editor = model_with_placeholders("a\u{202e} {\n  b\n}\n");

    // Act
    let in_line = shown_cell(&editor, ByteOffset::new(5));
    editor.toggle_outlining_at_line(LineIndex::new(0));
    let hidden = shown_cell(&editor, ByteOffset::new(9));

    // Assert
    assert_eq!((in_line, hidden), ((LineIndex::new(0), 8), (LineIndex::new(0), 13)));
}
