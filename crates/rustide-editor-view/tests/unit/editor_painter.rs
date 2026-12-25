//! Unit tests for the colors in which the painter draws the text of a row.

use rustide_theme::ThemeColor;

use crate::editor_painter::{ColoredRun, with_fading, with_text_colors};

/// The color of a keyword in these tests.
const KEYWORD: ThemeColor = ThemeColor::rgb(0x56, 0x9C, 0xD6);

/// The color of plain text in these tests.
const PLAIN: ThemeColor = ThemeColor::rgb(0xDC, 0xDC, 0xDC);

/// The color of the text over a mark in these tests.
const BLACK: ThemeColor = ThemeColor::rgb(0x00, 0x00, 0x00);

/// The color of the text over another mark.
const WHITE: ThemeColor = ThemeColor::rgb(0xFF, 0xFF, 0xFF);

/// Returns a run of `length` bytes in `color` that is not underlined.
const fn run(length: usize, color: ThemeColor) -> ColoredRun {
    ColoredRun { length, color, is_underlined: false }
}

/// Covers DEBUGRUN-040: the text over the next statement is drawn in the color of its mark exactly as far as the mark goes, and the rest of the line
/// keeps its colors.
#[test]
fn with_text_colors_when_marks_cover_parts_of_runs_should_recolor_exactly_their_columns() {
    let cases = [
        (
            "inside one run",
            "return total;",
            0,
            vec![run(6, KEYWORD), run(7, PLAIN)],
            vec![(7..12, BLACK)],
            vec![run(6, KEYWORD), run(1, PLAIN), run(5, BLACK), run(1, PLAIN)],
        ),
        ("over two runs", "return total;", 0, vec![run(6, KEYWORD), run(7, PLAIN)], vec![(0..12, BLACK)], vec![run(6, BLACK), run(6, BLACK), run(1, PLAIN)]),
        (
            "a view that is scrolled to the right",
            "turn total;",
            2,
            vec![run(4, KEYWORD), run(7, PLAIN)],
            vec![(0..8, BLACK)],
            vec![run(4, BLACK), run(2, BLACK), run(5, PLAIN)],
        ),
        ("characters of many bytes", "é = 𝄞;", 0, vec![run(10, PLAIN)], vec![(4..5, BLACK)], vec![run(5, PLAIN), run(4, BLACK), run(1, PLAIN)]),
        (
            "a later mark over an earlier one",
            "abcdef",
            0,
            vec![run(6, PLAIN)],
            vec![(0..4, BLACK), (2..6, WHITE)],
            vec![run(2, BLACK), run(2, WHITE), run(2, WHITE)],
        ),
        ("a mark behind the text in view", "abcdef", 0, vec![run(6, PLAIN)], vec![(10..20, BLACK)], vec![run(6, PLAIN)]),
        ("no mark", "abcdef", 0, vec![run(6, PLAIN)], vec![], vec![run(6, PLAIN)]),
    ];
    for (case, text, first_column, runs, colored, expected) in cases {
        // Act
        let recolored = with_text_colors(text, first_column, runs, &colored);

        // Assert
        assert_eq!(recolored, expected, "case: {case}");
    }
}

/// Covers SYNTAX-001: a link stays underlined under a mark that colors its text.
#[test]
fn with_text_colors_when_a_run_is_underlined_should_keep_the_underline() {
    // Arrange
    let link = ColoredRun { length: 4, color: KEYWORD, is_underlined: true };

    // Act
    let recolored = with_text_colors("link", 0, vec![link], &[(0..2, BLACK)]);

    // Assert
    assert_eq!(recolored, [ColoredRun { length: 2, color: BLACK, is_underlined: true }, ColoredRun { length: 2, color: KEYWORD, is_underlined: true }]);
}

/// Covers SYNTAX-090: unnecessary code keeps the color of its kind, is seen through by the one step whatever that is, and only where it is.
#[test]
fn with_fading_when_columns_are_faded_should_keep_the_colors_and_change_only_how_opaque_they_are() {
    // Arrange
    let link = ColoredRun { length: 4, color: KEYWORD, is_underlined: true };
    let runs = vec![link, run(6, PLAIN), run(2, BLACK)];

    // Act
    let faded = with_fading("link = 12;ab", 0, runs, &[&(2..6), &(8..11)], 0xAB);

    // Assert
    let expected = [
        ColoredRun { length: 2, ..link },
        ColoredRun { length: 2, color: KEYWORD.faded(0xAB), ..link },
        run(2, PLAIN.faded(0xAB)),
        run(2, PLAIN),
        run(2, PLAIN.faded(0xAB)),
        run(1, BLACK.faded(0xAB)),
        run(1, BLACK),
    ];
    assert_eq!(faded, expected);
}
