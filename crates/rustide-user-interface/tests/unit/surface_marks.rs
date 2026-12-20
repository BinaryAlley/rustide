//! Unit tests for [`SurfaceMarks`]: what it knows of marks over others. What it draws is tested where a text is shown.

use std::{ops::Range, sync::Arc};

use rustide_editor::{EditorModel, EditorSettings, TextMarks};
use rustide_text::{ByteOffset, LineEnding};

use crate::{SurfaceMarks, TextMarkKind};

/// The kind of the marks in these tests.
static KIND: TextMarkKind = TextMarkKind { id: "test.mark", order: 5, fill: |colors| colors.find_match, border: None, scroll_bar: None };

/// Returns `range` as offsets.
const fn offsets(range: Range<usize>) -> Range<ByteOffset> {
    ByteOffset::new(range.start)..ByteOffset::new(range.end)
}

#[test]
fn has_mark_over_when_asked_should_know_only_the_same_range_of_a_higher_kind() {
    // Arrange
    let model = EditorModel::new("cart cart\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    let placed = TextMarks::new(Arc::from([offsets(0..4), offsets(5..9)]), model.version()).expect("the ranges are in order");
    marks.set(&KIND, Some(placed));
    let cases = [
        ("the same range", 5..9, 4, true),
        ("a part of one", 5..8, 4, false),
        ("more than one", 0..9, 4, false),
        ("a kind of the same height", 5..9, 5, false),
    ];

    for (case, range, order, expected) in cases {
        // Act
        let is_over = marks.has_mark_over(&model, &offsets(range), order);

        // Assert
        assert_eq!(is_over, expected, "case: {case}");
    }
}
