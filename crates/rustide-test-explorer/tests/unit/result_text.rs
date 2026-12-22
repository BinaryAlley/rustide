//! Unit tests for [`ResultText`] and [`ResultTexts`].

use super::{LONGEST_TEXT, ResultText, ResultTexts};

/// Covers TESTEXP-130: a text of at most 4,096 characters is kept whole, and a longer one is cut after them and says so.
#[test]
fn new_when_the_text_is_longer_than_what_is_kept_should_keep_its_beginning_and_say_that_it_was_cut() {
    // Arrange
    let just_fitting = "é".repeat(LONGEST_TEXT);
    let too_long = format!("{just_fitting}x and more");

    // Act
    let (empty, fitting, cut) = (ResultText::new(""), ResultText::new(&just_fitting), ResultText::new(&too_long));

    // Assert
    assert_eq!((&*empty.text, empty.is_cut), ("", false));
    assert_eq!((&*fitting.text, fitting.is_cut), (just_fitting.as_str(), false));
    assert_eq!((&*cut.text, cut.is_cut), (just_fitting.as_str(), true));
}

/// Covers TESTEXP-023 and TESTEXP-130: the first line is that of the kept part, whatever characters the text holds.
#[test]
fn first_line_when_the_text_has_several_lines_should_return_the_first() {
    // Arrange
    let one_long_line = "a".repeat(LONGEST_TEXT.saturating_mul(3));
    let cases = [
        ("", ""),
        ("one line", "one line"),
        ("first\nsecond", "first"),
        ("first\r\nsecond", "first"),
        ("\nsecond", ""),
        ("\u{0}\u{1b}[31m", "\u{0}\u{1b}[31m"),
    ];

    for (text, expected) in cases {
        // Act
        let kept = ResultText::new(text);

        // Assert
        assert_eq!(kept.first_line(), expected, "{text:?}");
    }
    assert_eq!(ResultText::new(&one_long_line).first_line().len(), LONGEST_TEXT);
}

/// Covers TESTEXP-051: only the texts that a test left behind are kept.
#[test]
fn new_when_a_text_is_missing_should_keep_none_for_it() {
    // Act
    let texts = ResultTexts::new(Some("message"), None, Some("output"));

    // Assert
    assert_eq!(texts.message, Some(ResultText::new("message")));
    assert_eq!(texts.stack_trace, None);
    assert_eq!(texts.standard_output, Some(ResultText::new("output")));
    assert_eq!(ResultTexts::new(None, None, None), ResultTexts::default());
}
