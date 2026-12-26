//! Unit tests for [`text_between`].

use super::*;

/// A text of three lines.
struct ThreeLines;

impl TextLines for ThreeLines {
    fn line_count(&self) -> usize {
        3
    }

    fn line_text(&self, index: usize) -> Option<&str> {
        ["first", "", "third"].get(index).copied()
    }

    fn number_of(&self, index: usize) -> u64 {
        u64::try_from(index).unwrap_or(u64::MAX)
    }

    fn index_of(&self, number: u64) -> Option<usize> {
        usize::try_from(number).ok()
    }

    fn emptied_count(&self) -> u64 {
        0
    }

    fn widest_columns(&self) -> usize {
        5
    }
}

/// Covers IMMEDIATE-009: a part of one line has no line break, several lines have those of the system between them, and a place that is not in
/// the text adds nothing.
#[test]
fn text_between_when_called_should_join_the_lines_with_the_line_breaks_of_the_system() {
    // Arrange
    let line_break = LineEnding::of_system().as_str();
    let cases = [
        ((0, 1), (0, 3), "ir".to_owned()),
        ((0, 5), (1, 0), line_break.to_owned()),
        ((0, 3), (2, 2), format!("st{line_break}{line_break}th")),
        ((2, 4), (2, 9), String::new()),
    ];

    for (start, end, expected) in cases {
        // Act
        let text = text_between(&ThreeLines, OutputPlace { line: start.0, offset: start.1 }, OutputPlace { line: end.0, offset: end.1 });

        // Assert
        assert_eq!(text, expected, "{start:?} to {end:?}");
    }
}

/// Covers OUTPUT-063: what is said in the place of a line that is withheld stands there whole, also when only a part of the line is selected.
#[test]
fn text_between_told_when_a_line_is_withheld_should_have_the_words_in_its_place() {
    // Arrange
    let line_break = LineEnding::of_system().as_str();
    let (start, end) = (OutputPlace { line: 0, offset: 2 }, OutputPlace { line: 2, offset: 2 });

    for (withheld, expected) in [(0, ["(withheld)", "", "th"]), (2, ["rst", "", "(withheld)"]), (7, ["rst", "", "th"])] {
        // Act
        let text = text_between_told(&ThreeLines, start, end, |index| (index == withheld).then(|| "(withheld)".to_owned()));

        // Assert
        assert_eq!(text, expected.join(line_break), "line {withheld} is withheld");
    }
}
