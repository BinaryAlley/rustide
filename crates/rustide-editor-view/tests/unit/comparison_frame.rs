//! Unit tests for [`ComparisonFrame`].

use std::sync::atomic::AtomicBool;

use rustide_editor::{ComparedRows, DeclaredName, EditorModel, EditorSettings, ReferenceHints, RowArrangement, Selection, ZoomLevel};
use rustide_text::{ByteOffset, ComparedSide, ComparisonSummary, LineEnding, LineIndex, TextComparison, WhiteSpaceAtEnds};
use rustide_theme::Theme;

use crate::{
    comparison_frame::{ComparisonFrame, ComparisonMetrics, border_pieces, slanted_lines},
    comparison_modes::DifferenceDisplay,
    editor_frame::{EditorFrame, FrameRectangle, Viewport},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
};

/// What the tests show: 800 by 600 pixels from the top.
const VIEWPORT: Viewport = Viewport { scroll_top: 0.0, scroll_left: 0.0, width: 800.0, height: 600.0 };

/// Returns the geometry of `model` at 100% with 8 px characters.
fn geometry(model: &EditorModel) -> EditorGeometry {
    EditorGeometry::new(&Theme::dark().metrics, model.settings(), ZoomLevel::NORMAL, 8.0, model.snapshot().line_count(), InheritanceMarginPlace::Hidden)
}

/// Returns the frames of the left and the right text in `viewport`, each with the height of its rows.
fn frames(left: &str, right: &str, viewport: Viewport) -> [(ComparisonFrame, f32); 2] {
    let models = [left, right].map(|text| EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default()));
    let [left_text, right_text] = models.each_ref().map(EditorModel::snapshot);
    let comparison = TextComparison::try_new(&left_text, &right_text, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    let mut sides = [ComparedSide::Left, ComparedSide::Right].into_iter();
    models.map(|mut model| {
        let side = sides.next().expect("there are two sides");
        model.set_compared_rows(Some(ComparedRows::new(comparison.clone(), side)));
        let geometry = geometry(&model);
        let frame = EditorFrame::build(&model, &geometry, viewport);
        (ComparisonFrame::build(&model, &frame, &geometry, viewport).expect("the text is compared"), geometry.line_height)
    })
}

#[test]
fn build_when_the_text_is_not_compared_should_return_none() {
    // Arrange
    let model = EditorModel::new("a", LineEnding::LineFeed, EditorSettings::default());
    let geometry = geometry(&model);

    // Act
    let frame = ComparisonFrame::build(&model, &EditorFrame::build(&model, &geometry, VIEWPORT), &geometry, VIEWPORT);

    // Assert
    assert_eq!(frame, None);
}

/// Covers COMPARE-031 and COMPARE-033.
#[test]
fn build_when_lines_were_added_should_fill_them_at_the_right_and_leave_room_at_the_left() {
    // Act
    let [(left, row), (right, _)] = frames("a\nb", "a\nx\ny\nb", VIEWPORT);

    // Assert
    assert_eq!(left.lines, []);
    assert_eq!(left.fillers.iter().map(|filler| (filler.top, filler.height)).collect::<Vec<_>>(), [(row, 2.0 * row)], "the room of both lines is one piece");
    assert_eq!(right.fillers, []);
    let places: Vec<(f32, f32)> = right.lines.iter().map(|line| (line.top, line.height)).collect();
    assert_eq!(places, [(row, row), (2.0 * row, row)], "the lines join without a gap");
    assert!(right.lines.iter().all(|line| !line.has_words));
    assert_eq!((left.side, right.side), (ComparedSide::Left, ComparedSide::Right));
}

/// Covers COMPARE-031 and COMPARE-032.
#[test]
fn build_when_a_word_was_changed_should_mark_it_over_the_height_of_its_row_on_both_sides() {
    // Act
    let sides = frames("same\n\tlet first = one;", "same\n\tlet second = one;", VIEWPORT);

    // Assert
    for ((frame, row), width) in sides.into_iter().zip([5.0, 6.0]) {
        let [line] = frame.lines.as_slice() else { panic!("one line differs: {:?}", frame.lines) };
        let [word] = frame.words.as_slice() else { panic!("one word differs: {:?}", frame.words) };
        assert!(line.has_words);
        assert_eq!((word.top, word.height), (row, row));
        assert_eq!(word.width, width * 8.0);
    }
}

/// Covers COMPARE-053: the room for a hint between removed and added lines is filled like the added line below it.
#[test]
fn build_when_a_hint_stands_between_removed_and_added_lines_should_leave_no_gap() {
    // Arrange
    let [left, mut right] = ["a\nold\nb", "a\nnew\nb"].map(|text| EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default()));
    let comparison = TextComparison::try_new(&left.snapshot(), &right.snapshot(), WhiteSpaceAtEnds::Counted, &AtomicBool::new(false));
    let rows = ComparedRows::new(comparison.expect("nobody stops the comparison"), ComparedSide::Right).with_arrangement(RowArrangement::Joined);
    right.set_compared_rows(Some(rows));
    let declared = DeclaredName { start: ByteOffset::new(2), name: ByteOffset::new(2)..ByteOffset::new(5) };
    right.set_reference_hints(ReferenceHints::new(vec![declared], &right.snapshot()));
    right.show_reference_hints();
    let geometry = geometry(&right);

    // Act
    let frame = ComparisonFrame::build(&right, &EditorFrame::build(&right, &geometry, VIEWPORT), &geometry, VIEWPORT).expect("the text is compared");

    // Assert
    let [added] = frame.lines.as_slice() else { panic!("one line was added: {:?}", frame.lines) };
    assert!(added.row_top > 2.0 * geometry.line_height, "the hint has room above the line: {added:?}");
    assert!((added.top - 2.0 * geometry.line_height).abs() < 0.01, "the fill begins below the removed line: {added:?}");
    assert!((added.top + added.height - added.row_top - geometry.line_height).abs() < 0.01, "and ends with the row: {added:?}");
}

/// Covers COMPARE-111.
#[test]
fn build_when_the_view_is_scrolled_should_hold_only_what_is_in_view() {
    // Arrange
    let added = "x\n".repeat(5_000);
    let viewport = Viewport { scroll_top: 1_000.0, ..VIEWPORT };

    // Act
    let [(left, row), (right, _)] = frames("end", &format!("{added}end"), viewport);

    // Assert
    let filler = left.fillers.first().expect("the view is full of room");
    assert_eq!(left.fillers.len(), 1);
    assert!(filler.height <= VIEWPORT.height + 2.0 * row, "{filler:?}");
    assert!(right.lines.len() < 60, "{}", right.lines.len());
}

/// Covers COMPARE-111: of a long line only the marked words in view are worked out. Each of the others is looked up from the start of the line on with every
/// frame, which holds up the window for a line with thousands of them.
#[test]
fn build_when_a_long_line_has_many_changed_words_should_hold_only_those_in_view() {
    // Arrange
    let line = |changed: &str| (0..400).map(|number| format!("word{number} {changed}{number}; ")).collect::<Vec<_>>().concat();

    // Act
    let [_, (right, _)] = frames(&line("old"), &line("new"), VIEWPORT);

    // Assert
    let out_of_view = right.words.iter().filter(|word| word.left > VIEWPORT.width).count();
    assert!(!right.words.is_empty(), "words are marked");
    assert_eq!(out_of_view, 0, "of {} words", right.words.len());
}
/// Covers COMPARE-033.
#[test]
fn slanted_lines_when_called_should_lean_like_a_slash_and_stay_inside() {
    // Arrange
    let area = FrameRectangle { left: 40.0, top: 20.0, width: 100.0, height: 30.0 };

    // Act
    let lines = slanted_lines(area, 10.0, 0.0);

    // Assert
    assert!(lines.len() >= 10, "one line every 10 px: {}", lines.len());
    for ((from_left, from_top), (to_left, to_top)) in lines {
        assert!(from_left < to_left && from_top > to_top, "a line rises to the right");
        assert!((to_left - from_left - (from_top - to_top)).abs() < 0.01, "a line is as wide as high");
        assert!(from_left >= 40.0 && to_left <= 140.0 && to_top >= 20.0 && from_top <= 50.0);
    }
}

/// Covers COMPARE-033: the lines are part of the text, so they move with it.
#[test]
fn slanted_lines_when_the_text_is_scrolled_should_move_with_it() {
    // Arrange
    let area = |top: f32| FrameRectangle { left: 0.0, top, width: 100.0, height: 30.0 };

    // Act
    let (before, after) = (slanted_lines(area(20.0), 10.0, 0.0), slanted_lines(area(17.0), 10.0, 3.0));

    // Assert
    let moved: Vec<_> = before.into_iter().map(|((from_left, from_top), (to_left, to_top))| ((from_left, from_top - 3.0), (to_left, to_top - 3.0))).collect();
    assert_eq!(moved, after);
}

/// Covers COMPARE-091: each way to mark a difference fills or outlines its lines as it says.
#[test]
fn line_marks_when_given_a_display_mode_should_fill_or_outline_the_lines() {
    // Arrange
    let [_, (right, row)] = frames("a\nb", "a\nxy\nlonger\nb", VIEWPORT);
    let area = (100.0, 800.0);

    // Act
    let marks = [DifferenceDisplay::WholeLine, DifferenceDisplay::CodeContour, DifferenceDisplay::BlockOutline, DifferenceDisplay::MixedOutline]
        .map(|display| (right.line_fills(display, area), right.line_outlines(display, area)));

    // Assert
    let [(whole, no_box), (contour, no_contour_box), (no_fill, outline), (no_mixed_fill, mixed_outline)] = marks;
    assert_eq!(whole.iter().map(|(fill, _)| (fill.top, fill.width)).collect::<Vec<_>>(), [(row, 700.0), (2.0 * row, 700.0)]);
    let widths: Vec<f32> = contour.iter().map(|(fill, _)| fill.width).collect();
    assert!(matches!(widths.as_slice(), [short, long] if short < long && *long < 700.0), "{widths:?}");
    assert_eq!(outline, [FrameRectangle { left: 100.0, top: row, width: 700.0, height: 2.0 * row }], "a run of lines has one outline");
    assert_eq!(mixed_outline, outline);
    assert!(no_box.is_empty() && no_contour_box.is_empty() && no_fill.is_empty() && no_mixed_fill.is_empty());
}

/// Covers COMPARE-031: the strip with the signs ends before the text begins, at every zoom, so that no sign touches a text in the first column.
#[test]
fn sign_strip_when_the_text_begins_at_a_place_should_end_before_it() {
    for scale in [0.5, 1.0, 2.0] {
        // Arrange
        let metrics = ComparisonMetrics::of(&Theme::dark().metrics, scale, DifferenceDisplay::WholeLine);

        // Act
        let strip = metrics.sign_strip(100.0);

        // Assert
        assert!(strip.end < 100.0, "scale: {scale}, {strip:?}");
        assert!((strip.end - strip.start - metrics.sign_strip_width).abs() < 0.01, "scale: {scale}, {strip:?}");
    }
}

/// Covers COMPARE-091: an outline whose run goes on above the view has no edge at the top of the view.
#[test]
fn line_outlines_when_the_run_goes_on_out_of_view_should_go_on_too() {
    // Arrange
    let added = "x\n".repeat(200);
    let [_, (right, _)] = frames("a\nb", &format!("a\n{added}b"), Viewport { scroll_top: 50.0, ..VIEWPORT });

    // Act
    let outlines = right.line_outlines(DifferenceDisplay::BlockOutline, (100.0, 800.0));

    // Assert
    let [outline] = outlines.as_slice() else { panic!("there is one run: {outlines:?}") };
    assert!(outline.top < 0.0 && outline.top + outline.height > VIEWPORT.height, "{outline:?}");
}

/// Covers COMPARE-055: the row for folded lines says how many there are, has no number, and holds the caret at its start wherever that is in them.
#[test]
fn build_when_lines_are_folded_should_show_how_many_in_one_row() {
    // Arrange
    let text = |changed: &str| (0..20).map(|line| if line == 10 { changed.to_owned() } else { format!("line {line}") }).collect::<Vec<_>>().join("\n");
    let mut model = EditorModel::new(&text("new"), LineEnding::LineFeed, EditorSettings::default());
    let left = EditorModel::new(&text("old"), LineEnding::LineFeed, EditorSettings::default()).snapshot();
    let comparison = TextComparison::try_new(&left, &model.snapshot(), WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops it");
    model.set_compared_rows(Some(ComparedRows::new(comparison, ComparedSide::Right).with_summary(Some(ComparisonSummary::default()))));
    let inside = model.snapshot().line_start(LineIndex::new(4)).expect("the line is in the text");
    model.set_selection(Selection::caret(ByteOffset::new(inside.get() + 3)));
    let geometry = geometry(&model);

    // Act
    let frame = EditorFrame::build(&model, &geometry, VIEWPORT);

    // Assert
    let boxes: Vec<Option<&str>> = frame.rows.iter().map(|row| row.collapsed_box.as_ref().map(|folded| folded.text.as_str())).collect();
    assert_eq!(boxes, [Some("7 equal lines"), None, None, None, None, None, None, None, Some("6 equal lines")]);
    assert_eq!(frame.rows.iter().map(|row| row.is_folded).collect::<Vec<_>>(), boxes.iter().map(Option::is_some).collect::<Vec<_>>());
    assert!(frame.rows.iter().all(|row| row.is_folded == row.text.is_empty()), "the text of a folded line is not seen");
    assert_eq!(frame.carets, [(geometry.text_left, 0.0)]);
    assert_eq!(frame.caret_line_top, Some(0.0));
}

/// Covers COMPARE-032: half of the border is outside of the word, and it is as thick as it should be wherever it begins.
#[test]
fn border_pieces_when_called_should_lie_around_the_edge_with_the_whole_thickness() {
    let cases =
        [("whole pixels", 10.0, 2.0), ("between two pixels", 10.5, 1.8), ("anywhere", 10.3, 1.8), ("a thick one", 10.0, 3.0), ("a thin one", 10.2, 0.4)];
    for (case, left, thickness) in cases {
        // Arrange
        let area = FrameRectangle { left, top: 20.0, width: 30.0, height: 15.0 };

        // Act
        let pieces = border_pieces(area, thickness);

        // Assert: in a row through the middle of the word there is the border at the left and at the right.
        let in_middle: Vec<_> = pieces.iter().filter(|(piece, _)| piece.top <= 27.0 && piece.top + piece.height >= 28.0).collect();
        let covered = |start: f32, end: f32| -> f32 {
            in_middle.iter().map(|(piece, strength)| ((piece.left + piece.width).min(end) - piece.left.max(start)).max(0.0) * strength).sum()
        };
        assert!((covered(0.0, 25.0) - thickness).abs() < 0.05, "{case}: {in_middle:?}");
        assert!((covered(25.0, 60.0) - thickness).abs() < 0.05, "{case}: {in_middle:?}");
        let is_whole = |number: f32| (number - number.round()).abs() < f32::EPSILON;
        assert!(pieces.iter().all(|(piece, _)| [piece.left, piece.top, piece.width, piece.height].into_iter().all(is_whole)), "{case}: {pieces:?}");
        let (outside, inside) = (covered(0.0, 10.0), covered(11.0, 25.0));
        assert!(thickness < 1.0 || (outside > 0.0 && inside < thickness), "{case}: a part is outside of the word: {in_middle:?}");
    }
}

/// Covers COMPARE-032 and COMPARE-111: a word that is only partly in view has no border where the view ends, and its box is where it is without scrolling.
#[test]
fn build_when_the_view_is_scrolled_to_the_side_should_place_words_as_without() {
    // Arrange
    let line = |changed: &str| format!("\tsame é {changed} and as much again as before to the end of it");
    let scrolled = Viewport { scroll_left: 13.0, ..VIEWPORT };

    // Act
    let [(left, _), _] = frames(&line("firstword"), &line("other"), VIEWPORT);
    let [(left_scrolled, _), _] = frames(&line("firstword"), &line("other"), scrolled);

    // Assert
    let ([word], [cut]) = (left.words.as_slice(), left_scrolled.words.as_slice()) else { panic!("one word differs: {left:?}, {left_scrolled:?}") };
    assert_eq!(word.width, 9.0 * 8.0);
    assert!((cut.left + cut.width - (word.left + word.width - 13.0 * 8.0)).abs() < 0.01, "{word:?}, {cut:?}");
    assert!(cut.left + 8.0 < word.left, "its start is out of view: {word:?}, {cut:?}");
}
