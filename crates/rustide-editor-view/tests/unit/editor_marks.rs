//! Unit tests for [`EditorMarks`]: where marks are behind the text and in the scroll bar.

use std::{iter, ops::Range, sync::Arc};

use rustide_editor::{BraceStructureProvider, EditorModel, EditorSettings, Selection, StructureProvider, TextMarks, ZoomLevel};
use rustide_text::{ByteOffset, LineEnding, LineIndex};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{MarkTrack, TextMarkKind};

use super::EditorMarks;
use crate::{
    editor_frame::{EditorFrame, FrameRectangle, Viewport},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
};

/// The kind of the marks in these tests.
static KIND: TextMarkKind =
    TextMarkKind { id: "test.mark", order: 1, fill: caret_color, border: None, scroll_bar: Some(caret_color), text: None, margin_icon: None, line_bar: None };

/// A kind whose marks color their text and have an icon in the margin.
static STATEMENT: TextMarkKind = TextMarkKind {
    id: "test.statement",
    order: 2,
    fill: caret_color,
    border: None,
    scroll_bar: None,
    text: Some(caret_color),
    margin_icon: Some("show-next-statement"),
    line_bar: None,
};

/// The width of a character.
const CHARACTER: f32 = 8.0;

/// The height of the scroll bar.
const BAR: f32 = 600.0;

/// The height of a mark in it.
const MARK: f32 = 6.0;

/// The whole bar, beside a text without hints.
const TRACK: MarkTrack = MarkTrack { top: 0.0, height: BAR, mark_height: MARK, line_mark_height: MARK / 2.0, hint_height: 0.0 };

/// Returns a color of the theme.
fn caret_color(colors: &ThemeColors) -> ThemeColor {
    colors.caret
}

/// Returns a model of `text` with its regions found.
fn model(text: &str) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let snapshot = model.snapshot();
    model.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
    model
}

/// Returns marks at `places` in the text of `model` as it is now.
///
/// # Panics
///
/// Panics when `places` are no list of marks, which makes the test fail.
fn marks(model: &EditorModel, places: impl IntoIterator<Item = Range<usize>>) -> EditorMarks {
    let ranges: Arc<[Range<ByteOffset>]> = places.into_iter().map(|place| ByteOffset::new(place.start)..ByteOffset::new(place.end)).collect();
    let mut marks = EditorMarks::default();
    marks.set(&KIND, Some(TextMarks::new(ranges, model.version()).expect("the places are in order")));
    marks
}

/// Returns the rectangles of `marks` in a view of `model` that is scrolled `scroll_left` columns to the right, as their row, their first column in view and
/// their width in columns, rounded.
fn behind_text(marks: &EditorMarks, model: &EditorModel, scroll_left: f32) -> Vec<(f32, f32, f32)> {
    let theme = Theme::dark();
    let geometry =
        EditorGeometry::new(&theme.metrics, model.settings(), ZoomLevel::NORMAL, CHARACTER, model.snapshot().line_count(), InheritanceMarginPlace::Hidden);
    let viewport = Viewport { scroll_top: 0.0, scroll_left, width: 800.0, height: 600.0 };
    let frame = EditorFrame::build(model, &geometry, viewport);
    let colored = marks.behind_text(model, &frame, (&geometry, viewport), 1.0, &theme.colors);
    let in_cells = |place: &FrameRectangle| {
        ((place.top / geometry.line_height).round(), ((place.left - geometry.text_left) / CHARACTER).round(), (place.width / CHARACTER).round())
    };
    colored.iter().flat_map(|each| &each.places).map(in_cells).collect()
}

/// Returns the rectangles of the area at `places` in a view of `model` that is scrolled `scroll_left` columns to the right, as [`behind_text`] does.
fn searched_area(model: &EditorModel, places: &[(usize, usize)], scroll_left: f32) -> Vec<(f32, f32, f32)> {
    let theme = Theme::dark();
    let geometry =
        EditorGeometry::new(&theme.metrics, model.settings(), ZoomLevel::NORMAL, CHARACTER, model.snapshot().line_count(), InheritanceMarginPlace::Hidden);
    let viewport = Viewport { scroll_top: 0.0, scroll_left, width: 800.0, height: 600.0 };
    let frame = EditorFrame::build(model, &geometry, viewport);
    let ranges: Arc<[Range<ByteOffset>]> = places.iter().map(|(start, end)| ByteOffset::new(*start)..ByteOffset::new(*end)).collect();
    let mut marks = EditorMarks::default();
    marks.set_area(TextMarks::new(ranges, model.version()).ok());
    let in_cells = |place: &FrameRectangle| {
        ((place.top / geometry.line_height).round(), ((place.left - geometry.text_left) / CHARACTER).round(), (place.width / CHARACTER).round())
    };
    marks.searched_area(model, &frame, (&geometry, viewport)).iter().map(in_cells).collect()
}

/// Returns the places of `marks` in the scroll bar beside `model`.
fn in_scroll_bar(marks: &mut EditorMarks, model: &EditorModel) -> Vec<Range<f32>> {
    marks.follow_scroll_bar(model, TRACK);
    marks.in_scroll_bar(&Theme::dark().colors).into_iter().flat_map(|each| each.places).collect()
}

/// Covers QUICKFIND-014: a mark is as wide as its letters, and one that goes on in the next line covers the line end, as a selection does.
#[test]
fn behind_text_when_lines_have_marks_should_cover_their_columns() {
    let cases = [
        ("letters", "one two", 4..7, vec![(0.0, 4.0, 3.0)]),
        ("behind a tab", "\tone", 1..4, vec![(0.0, 4.0, 3.0)]),
        ("a tab", "a\tb", 1..2, vec![(0.0, 1.0, 3.0)]),
        ("characters of many bytes", "é𝄞x", 2..7, vec![(0.0, 1.0, 2.0)]),
        ("a line end", "one\ntwo", 3..4, vec![(0.0, 3.0, 1.0)]),
        ("lines, one of them empty", "one\n\ntwo", 1..7, vec![(0.0, 1.0, 3.0), (1.0, 0.0, 1.0), (2.0, 0.0, 2.0)]),
        ("an empty place", "one", 1..1, vec![(0.0, 1.0, 0.0)]),
        ("the place in an empty text", "", 0..0, vec![(0.0, 0.0, 0.0)]),
    ];
    for (case, text, place, expected) in cases {
        // Arrange
        let model = model(text);

        // Act
        let found = behind_text(&marks(&model, [place]), &model, 0.0);

        // Assert
        assert_eq!(found, expected, "{case}");
    }
}

/// Covers QUICKFIND-038: each line of the area has a rectangle up to one letter behind its text, and an empty place none. Where a line goes on to the left of
/// the view, the left border is out of view too.
#[test]
fn searched_area_when_lines_are_searched_should_have_a_rectangle_for_each() {
    for (text, places, scroll_left, expected) in [
        ("one\n\ntwo three", &[(1, 8)][..], 0.0, vec![(0.0, 1.0, 3.0), (1.0, 0.0, 1.0), (2.0, 0.0, 3.0)]),
        ("one two\none two", &[(0, 3), (8, 11)], 0.0, vec![(0.0, 0.0, 3.0), (1.0, 0.0, 3.0)]),
        ("one two", &[(3, 3)], 0.0, vec![]),
        ("one two three", &[(0, 13)], 4.0, vec![(0.0, -1.0, 10.0)]),
        ("one two three", &[(8, 13)], 4.0, vec![(0.0, 4.0, 5.0)]),
    ] {
        // Act
        let found = searched_area(&model(text), places, scroll_left);

        // Assert
        assert_eq!(found, expected, "{places:?} of {text:?}, scrolled by {scroll_left}");
    }
}

/// Covers AGENTS.md rule 46: of a very long line with very many marks only what is in view is worked out.
#[test]
fn behind_text_when_a_long_line_is_scrolled_should_have_only_what_is_in_view() {
    // Arrange
    let model = model(&format!("{}\nshort", "a".repeat(100_000)));
    let marks = marks(&model, (0..100_000).map(|index| index..index + 1));

    // Act
    let found = behind_text(&marks, &model, 50_000.0);

    // Assert
    assert!((50..=110).contains(&found.len()), "{} marks", found.len());
    assert_eq!(found.first(), Some(&(0.0, 0.0, 1.0)));
}

/// Covers QUICKFIND-014: what a collapsed region hides is not marked in the text, and the scroll bar shows it at the line that stands for the region.
#[test]
fn marks_when_they_are_in_a_collapsed_region_should_only_be_in_the_scroll_bar() {
    // Arrange
    let text = format!("block\n{{\n    cart;\n}}\n{}", "hay\n".repeat(20));
    let mut model = model(&text);
    let place = text.find("cart").map_or(0..0, |start| start..start + 4);
    let mut marks = marks(&model, [0..5, place]);
    let expanded = (behind_text(&marks, &model, 0.0).len(), in_scroll_bar(&mut marks, &model).len());

    // Act
    let is_collapsed = model.toggle_outlining_at_line(LineIndex::new(0));
    let collapsed = (behind_text(&marks, &model, 0.0).len(), in_scroll_bar(&mut marks, &model).len());

    // Assert
    assert!(is_collapsed);
    assert_eq!((expanded, collapsed), ((2, 2), (1, 1)));
}

#[test]
fn in_scroll_bar_when_marks_are_close_should_join_them_and_stay_inside_the_bar() {
    // Arrange
    let model = model(&"a\n".repeat(5_000));
    let mut marks = marks(&model, (0..5_000).filter(|line| !(1_000..4_000).contains(line)).map(|line| line * 2..line * 2 + 1));

    // Act
    let places = in_scroll_bar(&mut marks, &model);

    // Assert
    assert_eq!(places.len(), 2, "{places:?}");
    assert!(places.iter().all(|place| place.start >= 0.0 && place.end <= BAR), "{places:?}");
    assert!(places.windows(2).all(|pair| pair.first().map(|place| place.end) < pair.last().map(|place| place.start)), "{places:?}");
}

/// Covers QUICKFIND-014: the marks in the scroll bar follow an edit, and a bar of another height.
#[test]
fn follow_scroll_bar_when_the_text_or_the_height_changes_should_move_the_marks() {
    // Arrange
    let mut model = model(&format!("{}cart\n", "hay\n".repeat(50)));
    let mut marks = marks(&model, iter::once(200..204));
    let before = in_scroll_bar(&mut marks, &model);

    // Act
    model.set_selection(Selection::caret(ByteOffset::new(204)));
    let edited = model.insert_text(&"\nhay".repeat(50)).map(|()| in_scroll_bar(&mut marks, &model));
    marks.follow_scroll_bar(&model, MarkTrack { height: BAR / 2.0, ..TRACK });
    let lower = marks.in_scroll_bar(&Theme::dark().colors);

    // Assert
    let top = |places: &[Range<f32>]| places.first().map(|place| place.start);
    let edited = edited.expect("the text can be put in");
    assert!(top(&edited) < top(&before), "{before:?}, {edited:?}");
    let halved = lower.first().map_or(&[][..], |each| &each.places);
    assert!(top(halved) < top(&edited), "{edited:?}, {halved:?}");
}

#[test]
fn set_when_a_kind_has_marks_already_should_replace_them_and_take_them_away() {
    // Arrange
    let model = model("one two");
    let mut marks = marks(&model, [0..3, 4..7]);
    let one = TextMarks::new(Arc::from([ByteOffset::new(4)..ByteOffset::new(7)]), model.version()).expect("one range is in order");

    // Act
    marks.set(&KIND, Some(one));
    let replaced = behind_text(&marks, &model, 0.0);
    marks.set(&KIND, None);

    // Assert
    assert_eq!(replaced, [(0.0, 4.0, 3.0)]);
    assert!(behind_text(&marks, &model, 0.0).is_empty() && in_scroll_bar(&mut marks, &model).is_empty());
}

/// Returns marks of [`KIND`] at the first place of `places`, and of [`STATEMENT`] at the second.
///
/// # Panics
///
/// Panics when a place is no mark, which makes the test fail.
fn statement_marks(model: &EditorModel, places: [Range<usize>; 2]) -> EditorMarks {
    let [plain, statement] = places;
    let mut marks = marks(model, [plain]);
    let ranges: Arc<[Range<ByteOffset>]> = Arc::from([ByteOffset::new(statement.start)..ByteOffset::new(statement.end)]);
    marks.set(&STATEMENT, Some(TextMarks::new(ranges, model.version()).expect("one range is in order")));
    marks
}

/// Returns the geometry and the frame of a view of `model` that is scrolled `scroll_left` columns to the right.
fn frame_of(model: &EditorModel, scroll_left: f32) -> (EditorGeometry, Viewport, EditorFrame) {
    let theme = Theme::dark();
    let geometry =
        EditorGeometry::new(&theme.metrics, model.settings(), ZoomLevel::NORMAL, CHARACTER, model.snapshot().line_count(), InheritanceMarginPlace::Hidden);
    let viewport = Viewport { scroll_top: 0.0, scroll_left, width: 800.0, height: 600.0 };
    (geometry, viewport, EditorFrame::build(model, &geometry, viewport))
}

/// Covers DEBUGRUN-040: the text over a mark whose kind has a text color is drawn in it, in the columns of the mark that are in view, and the text over
/// other marks keeps its colors.
#[test]
fn text_colors_when_the_view_is_scrolled_should_tell_the_columns_in_view_of_each_line() {
    // Arrange
    let model = model("one\n    total = price;\n");
    let marks = statement_marks(&model, [0..3, 8..22]);
    let colors = Theme::dark().colors;

    for (scroll_left, expected) in [(0.0, 4..18), (6.0, 6..18)] {
        // Act
        let (geometry, viewport, frame) = frame_of(&model, scroll_left);
        let colored = marks.text_colors(&model, &frame, (&geometry, viewport), &colors);

        // Assert
        assert_eq!(colored, [(2, expected, colors.caret)], "scrolled by {scroll_left}");
    }
}

/// Covers DEBUGRUN-040: the icon of a kind stands beside the line in which its mark begins, also while that text is scrolled out of view sideways, and
/// beside no line in which the mark only goes on.
#[test]
fn margin_icons_when_a_mark_spans_lines_should_stand_beside_the_line_in_which_it_begins() {
    // Arrange
    let model = model("one\ntwo(\n  three);\nfour\n");
    let marks = statement_marks(&model, [0..3, 4..18]);

    for scroll_left in [0.0, 50.0] {
        // Act
        let (geometry, _, frame) = frame_of(&model, scroll_left);
        let icons = marks.margin_icons(&model, &frame);

        // Assert
        let in_rows: Vec<(usize, f32, &str)> = icons.iter().map(|(line, top, icon)| (*line, (top / geometry.line_height).round(), *icon)).collect();
        assert_eq!(in_rows, [(2, 1.0, "show-next-statement")], "scrolled by {scroll_left}");
    }
}
