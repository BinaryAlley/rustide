//! Unit tests for the change marks of the text editor.

use std::{ops::Range, rc::Rc};

use rustide_editor::{BraceStructureProvider, EditorModel, EditorSettings, StructureProvider, ZoomLevel};
use rustide_text::{ByteOffset, LineEnding, LineIndex, TextSnapshot, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{ChangeMarkKind, LineChange};

use crate::{
    change_tracking::{ChangeTracking, ComparedWith, FrameChangeMark, ResolvedChange, SavedDiff, ScrollBarLayout, ScrollBarMarks, with_previewed_lines},
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace, mark_top},
};

/// The width of a character in the drawn tests.
const CHARACTER_WIDTH: f32 = 8.0;

/// Returns a model of `text` with its regions found.
fn model(text: &str) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let snapshot = model.snapshot();
    model.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
    model
}

/// Returns the geometry of the Dark theme at 100% zoom for `model`.
fn geometry(model: &EditorModel) -> EditorGeometry {
    EditorGeometry::new(
        &Theme::dark().metrics,
        model.settings(),
        ZoomLevel::NORMAL,
        CHARACTER_WIDTH,
        model.snapshot().line_count(),
        InheritanceMarginPlace::Hidden,
    )
}

/// Returns the tracking of a text with `marks` compared with `compared_with`.
fn tracking(marks: Vec<ResolvedChange>, compared_with: ComparedWith) -> ChangeTracking {
    ChangeTracking { marks, compared_with, ..ChangeTracking::default() }
}

/// Returns a mark of `lines` of `kind` that is saved when `is_saved`.
fn mark(kind: ChangeMarkKind, lines: Range<usize>, is_saved: bool) -> ResolvedChange {
    ResolvedChange { kind, lines, is_saved }
}

/// Returns the marks drawn in the margin of a frame of `model`.
fn frame_marks(model: &EditorModel, tracking: &ChangeTracking) -> Vec<FrameChangeMark> {
    let geometry = geometry(model);
    let viewport = Viewport { scroll_top: 0.0, scroll_left: 0.0, width: 800.0, height: 600.0 };
    let frame = EditorFrame::build(model, &geometry, viewport);
    let triangle_height = Theme::dark().metrics.editor_change_mark_triangle_height.get() * geometry.scale;
    tracking.frame_marks(model, &frame, &geometry, 0.0, triangle_height)
}

/// Covers EDITOR-008: one box stands around neighboring lines of the same kind and saved state, and separate boxes around others.
#[test]
fn frame_marks_when_lines_touch_should_join_those_of_the_same_kind_and_state() {
    // Arrange
    let model = model("a\nb\nc\nd\n");
    let tracking = tracking(
        vec![
            mark(ChangeMarkKind::Changed, 0..1, false),
            mark(ChangeMarkKind::Changed, 1..2, false),
            mark(ChangeMarkKind::Changed, 2..3, true),
            mark(ChangeMarkKind::Added, 3..4, true),
        ],
        ComparedWith::LastCommit,
    );

    // Act
    let found = frame_marks(&model, &tracking);

    // Assert
    let line_height = geometry(&model).line_height;
    assert_eq!(found.len(), 3, "{found:?}");
    assert_eq!((found[0].kind, found[0].is_saved, found[0].height), (ChangeMarkKind::Changed, false, 2.0 * line_height));
    assert_eq!((found[1].kind, found[1].is_saved, found[1].height), (ChangeMarkKind::Changed, true, line_height));
    assert_eq!((found[2].kind, found[2].is_saved), (ChangeMarkKind::Added, true));
    assert!(found[0].top < found[1].top && found[1].top < found[2].top);
}

/// Covers EDITOR-008: a collapsed row counts as one row and takes the mark of the changes hidden in it, mixed kinds as changed, and not saved if one is not.
#[test]
fn frame_marks_when_a_row_is_collapsed_should_mark_the_hidden_changes_as_changed_and_unsaved() {
    // Arrange
    let mut model = model("class C\n{\n    a;\n    b;\n}\n");
    let collapsed = model.toggle_outlining_at_line(LineIndex::new(0));
    let in_a_row = tracking(vec![mark(ChangeMarkKind::Added, 2..3, true), mark(ChangeMarkKind::Changed, 3..4, false)], ComparedWith::LastCommit);

    // Act
    let found = frame_marks(&model, &in_a_row);

    // Assert
    assert!(collapsed, "the class collapses");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].kind, found[0].is_saved), (ChangeMarkKind::Changed, false));
    assert_eq!(found[0].height, geometry(&model).line_height, "a collapsed row is one row");
}

/// Covers EDITOR-133: a deletion is a triangle on the border between the two lines it was between.
#[test]
fn frame_marks_when_a_line_was_deleted_should_put_its_triangle_on_the_border() {
    // Arrange
    let model = model("a\nb\nc\n");
    let layout = geometry(&model);
    let deleted = tracking(vec![mark(ChangeMarkKind::Deleted, 1..1, false)], ComparedWith::LastCommit);

    // Act
    let found = frame_marks(&model, &deleted);

    // Assert
    assert_eq!(found.len(), 1, "{found:?}");
    let triangle = found[0];
    assert_eq!((triangle.kind, triangle.is_saved), (ChangeMarkKind::Deleted, false));
    let centre = triangle.top + triangle.height / 2.0;
    let border = layout.line_height;
    assert!((centre - border).abs() < 0.01, "{triangle:?} is centred on the border at {border}");
    assert!(triangle.height > 0.0 && triangle.height <= layout.line_height);
}

/// Covers EDITOR-133: the tooltip says in our own words what the mark stands for, kind and saved state.
#[test]
fn description_when_called_should_name_the_kind_and_saved_state() {
    // Arrange
    let cases = [
        (ChangeMarkKind::Added, false, false, "Added, not saved"),
        (ChangeMarkKind::Added, true, false, "Added, saved"),
        (ChangeMarkKind::Changed, false, false, "Changed, not saved"),
        (ChangeMarkKind::Changed, true, true, "Changed, saved"),
        (ChangeMarkKind::Deleted, false, false, "Deleted, not saved"),
        (ChangeMarkKind::Deleted, true, false, "Deleted, saved"),
    ];

    for (kind, is_saved, is_file_changes, expected) in cases {
        let mark = FrameChangeMark { kind, is_saved, is_file_changes, top: 0.0, height: 1.0 };

        // Act
        let description = mark.description();

        // Assert
        assert_eq!(description, expected);
    }
}

/// Covers EDITOR-007 and EDITOR-008: the changed lines of "File changes" are compared with the saved text, and a line changed since the save is unsaved.
#[test]
fn saved_diff_when_text_differs_from_saved_should_know_which_lines_are_unsaved() {
    // Arrange
    let saved = TextSnapshot::new("a\nb\nc\n", TextVersion::new(1));
    let current = TextSnapshot::new("a\nB\nc\nd\n", TextVersion::new(2));
    let saved_diff = SavedDiff::of(&saved, &current);
    let changed = LineChange { kind: ChangeMarkKind::Changed, range: ByteOffset::new(2)..ByteOffset::new(4) };
    let added = LineChange { kind: ChangeMarkKind::Added, range: ByteOffset::new(6)..ByteOffset::new(8) };
    let untouched = LineChange { kind: ChangeMarkKind::Changed, range: ByteOffset::new(4)..ByteOffset::new(6) };

    // Act
    let found = [saved_diff.is_saved(&changed), saved_diff.is_saved(&added), saved_diff.is_saved(&untouched)];

    // Assert
    assert_eq!(found, [false, false, true], "the changed and added lines are not saved, the untouched line is");
}

/// Covers EDITOR-038: the marks in the scroll bar lie inside it, in order, none shorter than the least height.
#[test]
fn scroll_bar_marks_when_marks_exist_should_stay_inside_the_bar_in_order() {
    // Arrange
    let text = "x\n".repeat(100);
    let model = model(&text);
    let display = model.outlining().display_map();
    let tracking = tracking(
        vec![mark(ChangeMarkKind::Added, 10..12, false), mark(ChangeMarkKind::Changed, 50..51, true), mark(ChangeMarkKind::Deleted, 80..80, false)],
        ComparedWith::LastCommit,
    );

    // Act
    let layout = ScrollBarLayout { rows: 101, visible: 20, track: 300.0, minimum: 3.0 };
    let found = tracking.scroll_bar_marks(display, model.snapshot().line_count(), layout);

    // Assert
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.iter().all(|mark| mark.top >= 0.0 && mark.top + mark.height <= 300.0 && mark.height >= 3.0), "{found:?}");
    assert!(found.windows(2).all(|pair| pair[0].top < pair[1].top), "{found:?}");
    assert_eq!(found[2].kind, ChangeMarkKind::Deleted);
}

/// Covers SPLIT-006: each pane of a split editor keeps the marks of its own scroll bar, so that neither works out the other's again with every frame.
#[test]
fn exchange_scroll_bar_marks_when_two_scroll_bars_take_turns_should_keep_the_marks_of_each() {
    // Arrange
    let text = "x\n".repeat(100);
    let model = model(&text);
    let display = model.outlining().display_map();
    let line_count = model.snapshot().line_count();
    let mut tracking = tracking(vec![mark(ChangeMarkKind::Added, 60..62, false)], ComparedWith::LastCommit);
    let high = ScrollBarLayout { rows: 101, visible: 20, track: 300.0, minimum: 3.0 };
    let low = ScrollBarLayout { rows: 101, visible: 10, track: 150.0, minimum: 3.0 };
    let mut of_other_pane = ScrollBarMarks::default();
    let in_high = tracking.scroll_bar_marks(display, line_count, high);
    tracking.exchange_scroll_bar_marks(&mut of_other_pane);
    let in_low = tracking.scroll_bar_marks(display, line_count, low);

    // Act
    tracking.exchange_scroll_bar_marks(&mut of_other_pane);
    let in_high_again = tracking.scroll_bar_marks(display, line_count, high);
    tracking.exchange_scroll_bar_marks(&mut of_other_pane);
    let in_low_again = tracking.scroll_bar_marks(display, line_count, low);

    // Assert
    assert!(Rc::ptr_eq(&in_high, &in_high_again), "the marks of the high scroll bar were kept while the low one was drawn");
    assert!(Rc::ptr_eq(&in_low, &in_low_again), "the marks of the low scroll bar were kept while the high one was drawn");
    let tops = (in_high.first().map(|mark| mark.top), in_low.first().map(|mark| mark.top));
    assert!(tops.0 > tops.1 && tops.1.is_some(), "each scroll bar has the mark at its own height: {tops:?}");
}

/// Covers EDITOR-038 and the operator's comparison with Visual Studio (2026-12-21): a mark in the scroll bar is as tall as the lines it covers, and a
/// deletion is a box as tall as a line, starting just above the line and reaching the changed lines after it.
#[test]
fn scroll_bar_marks_when_a_mark_covers_lines_should_be_as_tall_as_its_lines() {
    // Arrange: one changed line, two added lines, a deletion, then two changed lines.
    let text = "x\n".repeat(22);
    let model = model(&text);
    let display = model.outlining().display_map();
    let tracking = tracking(
        vec![
            mark(ChangeMarkKind::Changed, 5..6, true),
            mark(ChangeMarkKind::Added, 10..12, true),
            mark(ChangeMarkKind::Deleted, 15..15, false),
            mark(ChangeMarkKind::Changed, 16..18, true),
        ],
        ComparedWith::LastCommit,
    );
    let layout = ScrollBarLayout { rows: 22, visible: 5, track: 300.0, minimum: 3.0 };

    // Act
    let found = tracking.scroll_bar_marks(display, model.snapshot().line_count(), layout);

    // Assert
    assert_eq!(found.len(), 4, "{found:?}");
    let step =
        mark_top(1.0, layout.rows, layout.visible, layout.track, layout.minimum) - mark_top(0.0, layout.rows, layout.visible, layout.track, layout.minimum);
    let is_near = |actual: f32, expected: f32| (actual - expected).abs() < 0.01;
    assert!(step > layout.minimum, "the test layout has room for lines: step {step}");
    assert!(is_near(found[0].height, step + layout.minimum), "one changed line: {found:?}");
    assert!(is_near(found[1].height, 2.0 * step + layout.minimum), "two added lines: {found:?}");
    assert!(is_near(found[2].height, step + layout.minimum), "a deletion as tall as a line: {found:?}");
    let boundary = mark_top(15.0, layout.rows, layout.visible, layout.track, layout.minimum);
    assert!(is_near(found[2].top, boundary - layout.minimum / 2.0), "the deletion starts just above the line: {found:?}");
    assert!(found[2].top + found[2].height > found[3].top, "the deletion reaches the changed lines after it: {found:?}");
    assert!(is_near(found[3].height, 2.0 * step + layout.minimum), "two changed lines: {found:?}");
}

/// Covers RENAME-011: previewed lines are drawn as changed and not saved, and a marked line keeps its kind.
#[test]
fn with_previewed_lines_when_marks_are_there_should_cut_them_at_the_lines() {
    let mark = |kind, lines: Range<usize>, is_saved| ResolvedChange { kind, lines, is_saved };
    let (added, changed, deleted) = (ChangeMarkKind::Added, ChangeMarkKind::Changed, ChangeMarkKind::Deleted);
    // Arrange
    let marks = [mark(added, 2..6, true), mark(deleted, 8..8, true), mark(changed, 9..10, false)];

    // Act
    let drawn = with_previewed_lines(&marks, &[1..3, 4..5, 7..9, 20..21]);

    // Assert
    let expected = [
        mark(changed, 1..2, false),
        mark(added, 2..3, false),
        mark(added, 3..4, true),
        mark(added, 4..5, false),
        mark(added, 5..6, true),
        mark(changed, 7..8, false),
        mark(deleted, 8..8, true),
        mark(changed, 8..9, false),
        mark(changed, 9..10, false),
        mark(changed, 20..21, false),
    ];
    assert_eq!(drawn, expected);
    assert_eq!(with_previewed_lines(&marks, &[]), marks);
}
