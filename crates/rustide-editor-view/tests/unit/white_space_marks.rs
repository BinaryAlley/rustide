//! Unit tests for the places of the marks of white space in a frame.

use rustide_editor::{EditorModel, EditorSettings, InvisibleCharacters, ZoomLevel};
use rustide_text::LineEnding;
use rustide_theme::Theme;

use super::{WhiteSpaceKind, white_space_in};
use crate::{
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
};

/// The width of a character in these tests.
const CHARACTER_WIDTH: f32 = 7.0;

/// A mark as these tests see it: the row it is in, the column where it begins, how many columns it takes, and what it marks.
type SeenMark = (usize, f32, f32, WhiteSpaceKind);

/// Returns the marks of `text` in a view that is scrolled `scroll_left` columns to the right, with white space shown when `is_shown` says so.
fn marks_of(text: &str, scroll_left: f32, is_shown: bool) -> Vec<SeenMark> {
    let settings = EditorSettings {
        invisible_characters: InvisibleCharacters { should_show_white_space: is_shown, ..InvisibleCharacters::default() },
        ..EditorSettings::default()
    };
    let model = EditorModel::new(text, LineEnding::LineFeed, settings);
    let geometry = EditorGeometry::new(
        &Theme::dark().metrics,
        model.settings(),
        ZoomLevel::NORMAL,
        CHARACTER_WIDTH,
        model.snapshot().line_count(),
        InheritanceMarginPlace::Hidden,
    );
    let viewport = Viewport { scroll_top: 0.0, scroll_left, width: 400.0, height: 200.0 };
    let frame = EditorFrame::build(&model, &geometry, viewport);
    white_space_in(&model, &frame, (&geometry, viewport))
        .into_iter()
        .map(|mark| {
            let row = (mark.place.top / geometry.line_height).round();
            let column = (mark.place.left - geometry.text_left) / CHARACTER_WIDTH + scroll_left;
            assert!((mark.place.height - geometry.line_height).abs() < 0.01, "a mark has the height of its row: {mark:?}");
            (rustide_editor::to_count(row), column.round(), (mark.place.width / CHARACTER_WIDTH).round(), mark.kind)
        })
        .collect()
}

/// Covers INVISCHAR-001 and INVISCHAR-003: every space and every tab in view has a mark over exactly the columns it takes, and nothing else has one.
#[test]
fn white_space_in_when_it_is_shown_should_mark_every_space_and_tab_over_its_columns() {
    let cases = [
        ("no text", "", vec![]),
        ("no white space", "abc\r\nd", vec![]),
        ("spaces before, in and after the text", " a  b ", vec![(0, 0.0, 1.0), (0, 2.0, 1.0), (0, 3.0, 1.0), (0, 5.0, 1.0)]),
        ("a space of another kind", "a\u{a0}b\u{3000}", vec![]),
        ("the second line", "a\n b", vec![(1, 0.0, 1.0)]),
        ("behind characters of several bytes", "é𝄞 x", vec![(0, 2.0, 1.0)]),
    ];
    for (case, text, expected) in cases {
        // Act
        let marks = marks_of(text, 0.0, true);

        // Assert
        let expected: Vec<SeenMark> = expected.into_iter().map(|(row, column, width)| (row, column, width, WhiteSpaceKind::Space)).collect();
        assert_eq!(marks, expected, "case: {case}");
    }
    assert_eq!(marks_of("\ta\t b", 0.0, true), [(0, 0.0, 4.0, WhiteSpaceKind::Tab), (0, 5.0, 3.0, WhiteSpaceKind::Tab), (0, 8.0, 1.0, WhiteSpaceKind::Space)]);
}

/// Covers INVISCHAR-001: a tab that begins left of the view keeps its whole width, so that its arrow does not change while the view scrolls.
#[test]
fn white_space_in_when_a_tab_begins_left_of_the_view_should_keep_its_width() {
    // Act
    let marks = marks_of("a\t b", 2.0, true);

    // Assert
    assert_eq!(marks, [(0, 1.0, 3.0, WhiteSpaceKind::Tab), (0, 4.0, 1.0, WhiteSpaceKind::Space)]);
}

/// Covers INVISCHAR-004.
#[test]
fn white_space_in_when_it_is_not_shown_should_mark_nothing() {
    // Act
    let marks = marks_of(" a\tb ", 0.0, false);

    // Assert
    assert_eq!(marks, []);
}

/// Covers INVISCHAR-003: only what is in view is marked, so a long line costs no more than a short one.
#[test]
fn white_space_in_when_a_line_is_longer_than_the_view_should_mark_only_what_is_in_view() {
    // Act
    let marks = marks_of(&" ".repeat(10_000), 100.0, true);

    // Assert
    assert!(marks.len() < 100, "marks: {}", marks.len());
    assert!(marks.iter().all(|(_, column, ..)| *column >= 100.0));
}
