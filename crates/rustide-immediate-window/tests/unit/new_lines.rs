//! Unit tests for [`NewLines`].

use super::*;

/// The input that the tests write for.
const INPUT: InputMark = InputMark { number: 3, is_from_agent: false };

/// Returns the texts of the lines of `new` with what they are.
fn texts(new: &NewLines) -> Vec<(&str, LineKind)> {
    new.lines.iter().map(|line| (line.text.as_str(), line.kind)).collect()
}

/// Covers IMMEDIATE-005: a line of a refusal is shown in part when it is too long, counted in characters, and the lines around it stay whole.
#[test]
fn of_answer_when_one_line_is_too_long_should_shorten_only_that_one() {
    // Arrange
    let shown = "\u{e9}".repeat(MAXIMUM_LINE_LENGTH);
    let words = format!("first\n{shown}\u{e9}\n{shown}");

    // Act
    let new = NewLines::of_answer(&ExpressionAnswer::Refused { words }, INPUT);

    // Assert
    let expected = [
        ("first", LineKind::Error),
        (shown.as_str(), LineKind::Error),
        ("1 more character of this line is not shown.", LineKind::Message),
        (shown.as_str(), LineKind::Error),
    ];
    assert_eq!(texts(&new), expected);
    assert_eq!(new.skipped_count, 0);
}

/// Covers IMMEDIATE-014: only the newest lines are made ready, and the others are counted, also when it is the remarks that are too many.
#[test]
fn of_answer_when_there_are_too_many_lines_should_keep_the_newest() {
    // Arrange
    let many = (0..MAXIMUM_LINES + 2).map(|index| format!("{index}\n")).collect::<String>();
    let long = format!("{}\n", "9".repeat(MAXIMUM_LINE_LENGTH + 2)).repeat(2) + &many;

    // Act
    let [of_many, of_long] = [many, long].map(|text| NewLines::of_answer(&ExpressionAnswer::Value { text, members: Ok(Vec::new()), other_count: 1 }, INPUT));

    // Assert
    for (new, skipped_count) in [(of_many, 3), (of_long, 5)] {
        assert_eq!((new.lines.len(), new.skipped_count), (MAXIMUM_LINES, skipped_count));
        assert_eq!(new.lines.back().map(|line| line.text.as_str()), Some("1 more member is not shown."));
    }
}
