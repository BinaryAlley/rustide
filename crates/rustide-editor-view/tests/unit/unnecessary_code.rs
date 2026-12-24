//! Unit tests for the places of unnecessary code in a frame.

use std::ops::Range;

use rustide_editor::{EditorModel, EditorSettings, ZoomLevel};
use rustide_language::{UnnecessaryCode, UnnecessaryCodeKind};
use rustide_text::{ByteOffset, LineEnding};
use rustide_theme::Theme;

use super::columns_of;
use crate::{
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
};

/// Returns the columns that are faded with pieces at `ranges` of `text`, when the view is scrolled `scroll_left` columns to the right.
fn faded_with(text: &str, ranges: &[(usize, usize)], scroll_left: f32) -> Vec<(usize, Range<usize>)> {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let pieces = ranges
        .iter()
        .map(|&(start, end)| UnnecessaryCode { range: ByteOffset::new(start)..ByteOffset::new(end), kind: UnnecessaryCodeKind::UnreachableStatement });
    model.set_unnecessary_code(pieces.collect(), model.version());
    let geometry =
        EditorGeometry::new(&Theme::dark().metrics, model.settings(), ZoomLevel::NORMAL, 7.0, model.snapshot().line_count(), InheritanceMarginPlace::Hidden);
    let viewport = Viewport { scroll_top: 0.0, scroll_left, width: 800.0, height: 200.0 };
    let frame = EditorFrame::build(&model, &geometry, viewport);
    columns_of(model.unnecessary_code().iter(), &model, &frame, geometry.columns_in(viewport.width))
}

/// Covers SYNTAX-090: exactly the text of the pieces is faded, on every line that they are on, and what is in several of them once.
#[test]
fn columns_of_when_pieces_are_in_view_should_cover_their_text_once() {
    let cases = [
        ("no piece", "return 1;", vec![], 0.0, vec![]),
        ("a part of a line", "a (int)b", vec![(2, 7)], 0.0, vec![(1, 2..7)]),
        ("one inside another", "x (long)2;", vec![(0, 10), (2, 8)], 0.0, vec![(1, 0..10)]),
        ("two beside each other", "(int)(int)a", vec![(0, 5), (5, 10)], 0.0, vec![(1, 0..10)]),
        ("over several lines", "a\nif (b)\n\n    c();\nd", vec![(2, 18)], 0.0, vec![(2, 0..6), (4, 0..8)]),
        ("behind a tab", "\tthis.a", vec![(1, 5)], 0.0, vec![(1, 4..8)]),
        ("behind characters of several bytes", "é𝄞 this", vec![(7, 11)], 0.0, vec![(1, 3..7)]),
        ("in a view that is scrolled to the right", "a (int)b", vec![(2, 7)], 4.0, vec![(1, 4..7)]),
        ("left of a view that is scrolled to the right", "a (int)b", vec![(0, 1)], 4.0, vec![]),
    ];
    for (case, text, ranges, scroll_left, expected) in cases {
        // Act
        let faded = faded_with(text, &ranges, scroll_left);

        // Assert
        assert_eq!(faded, expected, "case: {case}");
    }
}
