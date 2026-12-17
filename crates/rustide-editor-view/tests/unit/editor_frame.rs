//! Unit tests for [`EditorFrame`].

use std::fmt::Write as _;

use rustide_editor::{BraceStructureProvider, EditorModel, EditorSettings, Selection, StructureProvider, ZoomLevel};
use rustide_text::{ByteOffset, LineEnding, LineIndex};
use rustide_theme::Theme;

use crate::{
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::EditorGeometry,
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

/// Returns the geometry of `model` at 100% with 8 px characters.
fn geometry(model: &EditorModel) -> EditorGeometry {
    EditorGeometry::new(&Theme::dark().metrics, model.settings(), ZoomLevel::NORMAL, 8.0, model.snapshot().line_count())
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
    let collapsed_box = header.collapsed_box.expect("EDITOR-016: the collapsed row has a box");
    assert!(collapsed_box.left > header.text_left);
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
    assert!(selected.caret.is_some());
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
