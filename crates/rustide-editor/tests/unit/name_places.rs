//! Unit tests for [`NamePlaces`].

use std::{ops::Range, sync::Arc};

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::{ColumnLayout, EditorError, NamePlaces};

/// Returns the places at `ranges` of `text`.
fn places_in(text: &str, ranges: &[(usize, usize)]) -> Result<NamePlaces, EditorError> {
    let ranges: Arc<[Range<ByteOffset>]> = ranges.iter().map(|(start, end)| ByteOffset::new(*start)..ByteOffset::new(*end)).collect();
    NamePlaces::new(TextSnapshot::new(text, TextVersion::default()), ranges, ColumnLayout::from(4))
}

#[test]
fn new_when_places_are_on_lines_should_tell_the_lines_joined() {
    // Arrange
    let text = "ab ab\nab\nx\nab";

    // Act
    let places = places_in(text, &[(0, 2), (3, 5), (6, 8), (11, 13)]).expect("the places are in order");

    // Assert
    assert_eq!(places.lines().as_ref(), [0..2, 3..4]);
    assert_eq!(places.ranges().len(), 4);
}

#[test]
fn new_when_places_do_not_fit_the_text_should_be_refused() {
    let cases: [(&str, &[(usize, usize)]); 4] =
        [("overlapping", &[(0, 2), (1, 3)]), ("over a line break", &[(3, 7)]), ("behind the end", &[(40, 42)]), ("reaching behind the end", &[(11, 20)])];
    for (case, ranges) in cases {
        // Act
        let result = places_in("ab ab\nab\nx\nab", ranges);

        // Assert
        assert!(matches!(result, Err(EditorError::MarksOutOfOrder { .. })), "case: {case}, {result:?}");
    }
}

#[test]
fn widest_columns_when_the_name_grows_should_be_that_of_the_line_that_is_widest_then() {
    // Arrange
    let text = "ab ab ab\nab and a long line\nshort";
    let places = places_in(text, &[(0, 2), (3, 5), (6, 8), (9, 11)]).expect("the places are in order");

    // Act
    let widest = [0, 2, 20].map(|columns| places.widest_columns(columns));

    // Assert
    assert_eq!(widest, [16, 18, 62]);
}

#[test]
fn widest_columns_when_a_tab_follows_a_name_should_be_enough_and_less_than_two_tabs_more() {
    // Arrange
    let places = places_in("ab\tc", &[(0, 2)]).expect("the place is in the text");

    for (name_columns, drawn) in [(0, 5), (1, 5), (3, 5), (4, 9), (7, 9)] {
        // Act
        let widest = places.widest_columns(name_columns);

        // Assert
        assert!((drawn..drawn + 2 * 4).contains(&widest), "{name_columns}: {widest}");
    }
}

#[test]
fn new_when_there_are_no_places_should_have_no_lines() {
    // Act
    let places = places_in("", &[]).expect("no places are in order");

    // Assert
    assert!(places.lines().is_empty());
    assert_eq!((places.widest_columns(9), places.snapshot().length()), (0, ByteOffset::default()));
}
