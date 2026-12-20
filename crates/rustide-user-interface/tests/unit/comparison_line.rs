//! Unit tests for [`ComparisonLine`].

use crate::comparison_line::{ComparisonLine, MOST_COLUMNS, drawn_columns};

/// Covers FILECMD-043: a tab takes room, and a character that turns the direction of writing around cannot make a version look like another one.
#[test]
fn new_when_a_character_is_special_should_show_it_and_know_its_place() {
    let cases = [
        ("plain", "plain", [(0, 0), (3, 3), (5, 5)]),
        ("\tx", "    x", [(0, 0), (1, 4), (2, 5)]),
        ("ab\tx", "ab  x", [(2, 2), (3, 4), (4, 5)]),
        ("a\u{202E}b", "a\u{FFFD}b", [(1, 1), (4, 4), (5, 5)]),
    ];
    for (line, text, places) in cases {
        // Act
        let shown = ComparisonLine::new(line);

        // Assert
        assert_eq!(shown.text, text, "{line:?}");
        for (offset, drawn) in places {
            assert_eq!((shown.drawn_range(&(0..offset)), shown.offset_in_line(drawn)), (0..drawn, offset), "{line:?}");
        }
        assert!(drawn_columns(line) >= text.chars().count(), "{line:?}");
    }
}

#[test]
fn new_when_the_line_is_very_long_should_cut_it_and_take_its_end_for_the_whole_rest() {
    // Arrange
    let line = "x".repeat(3 * MOST_COLUMNS);

    // Act
    let shown = ComparisonLine::new(&line);

    // Assert
    assert_eq!(shown.text.chars().count(), MOST_COLUMNS + 1);
    assert_eq!(shown.offset_in_line(shown.text.len()), line.len());
    assert_eq!(drawn_columns(&line), MOST_COLUMNS + 1);
}
