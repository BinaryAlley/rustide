//! Unit tests for [`ScrollBarMarks`]: what it looks up again after an edit is what it would find from the start.

use std::ops::Range;

use rustide_editor::{EditorModel, EditorSettings, Selection, TextMarks};
use rustide_text::{ByteOffset, LineEnding, LineIndex};

use super::{Pixels, ScrollBarMarks};
use crate::{MarkTrack, TextMarkKind};

/// The kind of the marks in these tests.
static KIND: TextMarkKind = TextMarkKind {
    id: "test.mark",
    order: 1,
    fill: |colors| colors.find_match,
    border: None,
    scroll_bar: Some(|colors| colors.find_match_scroll_bar),
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// The height of the scroll bar.
const BAR: f32 = 300.0;

/// The height of a mark in it.
const MARK: f32 = 6.0;

/// The whole bar, beside a text without hints.
const TRACK: MarkTrack = MarkTrack { top: 0.0, height: BAR, mark_height: MARK, line_mark_height: MARK / 2.0, hint_height: 0.0 };

/// Returns the only list of places of `marks`.
fn places(marks: &ScrollBarMarks) -> Vec<Range<f32>> {
    marks.places().flat_map(|(_, places)| places).collect()
}

#[test]
fn follow_when_the_text_was_edited_should_have_the_same_places_as_made_anew() {
    let line = "cart hay\n";
    let cases = [
        ("a letter in a mark", 900..900, "x", true),
        ("a letter elsewhere", 905..905, "x", true),
        ("a mark deleted", 900..904, "", true),
        ("a line end deleted", 908..909, "", false),
        ("a line more", 908..908, "\n", false),
        ("many lines deleted but one", 900..1_800, "\n", false),
        ("lines replaced by as many", 900..918, "a\nb\n", true),
    ];
    for (case, place, text, is_followed) in cases {
        // Arrange
        let mut model = EditorModel::new(&line.repeat(1_000), LineEnding::LineFeed, EditorSettings::default());
        // Only a part of the lines have a mark, so that there are gaps.
        let ranges = (0..1_000).filter(|number| number % 50 == 0).map(|number| number * line.len());
        let marks = TextMarks::new(ranges.map(|start| ByteOffset::new(start)..ByteOffset::new(start + 4)).collect(), model.version());
        let marks = [(&KIND, marks.expect("the places are in order"))];
        let mut followed = ScrollBarMarks::new(&marks, &model, TRACK);
        let before = places(&followed);

        // Act
        model.set_selection(Selection::new(ByteOffset::new(place.start), ByteOffset::new(place.end)));
        let edited = if text.is_empty() { model.delete_forward() } else { model.insert_text(text) };
        let has_followed = followed.follow(&marks, &model, TRACK);

        // Assert
        assert_eq!((edited, has_followed, before.len()), (Ok(()), is_followed, 20), "{case}");
        if has_followed {
            assert_eq!(places(&followed), places(&ScrollBarMarks::new(&marks, &model, TRACK)), "{case}");
        }
    }
}

#[test]
fn follow_when_the_bar_has_another_height_should_say_that_it_is_another() {
    // Arrange
    let model = EditorModel::new("cart", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = ScrollBarMarks::new(&[], &model, TRACK);

    // Act
    let outcomes =
        [TRACK, MarkTrack { height: BAR * 2.0, ..TRACK }, MarkTrack { mark_height: MARK * 2.0, ..TRACK }].map(|track| marks.follow(&[], &model, track));

    // Assert
    assert_eq!(outcomes, [true, false, false]);
}

#[test]
fn first_row_at_when_asked_for_each_pixel_should_be_the_first_row_of_it_or_below() {
    for last_row in [0, 1, 7, 294, 295, 100_000] {
        // Arrange
        let model = EditorModel::new(&"\n".repeat(last_row), LineEnding::LineFeed, EditorSettings::default());
        let pixels = Pixels { display: model.outlining().display_map(), hint_height: 0.0, last_row, last: 294 };

        for pixel in 0..=294 {
            // Act
            let row = pixels.first_row_at(pixel);

            // Assert
            assert!(row > last_row || pixels.of_row(row) >= pixel, "pixel {pixel} of {last_row} rows: {row}");
            assert!(row == 0 || pixels.of_row(row - 1) < pixel, "pixel {pixel} of {last_row} rows: {row} is not the first");
        }
    }
}

/// Covers EDITOR-037: the hints above a row move its mark down, as they move the row.
#[test]
fn of_row_when_hints_are_above_should_be_where_they_move_the_row() {
    // Arrange
    let model = EditorModel::new(&"x\n".repeat(999), LineEnding::LineFeed, EditorSettings::default());
    let display = model.outlining().display_map().clone().with_hints((0..100).map(LineIndex::new));
    let track = MarkTrack { hint_height: 1.0, ..TRACK };

    // Act
    let [plain, hinted] = [TRACK, track].map(|each| Pixels::new(&display, each).of_row(100));

    // Assert
    assert_eq!([plain, hinted], [29, 54], "200 of 1,099 heights of a row down instead of 100 of 999");
}
