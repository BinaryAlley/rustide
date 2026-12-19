//! Unit tests for cutting the texts of a row of the question dialog's list.

use gpui::{Empty, TestAppContext, Window, px, size};
use rustide_theme::Theme;

use crate::{
    QuestionItem,
    question_row_text::{MOST_CHARACTERS, MOST_TOOLTIP_CHARACTERS, QuestionRowText, full_text_in_lines},
    text_measure::text_width,
};

/// Runs `work` with a window to measure texts in, and returns what it returns.
fn in_window<T>(work: impl FnOnce(&Window) -> T) -> Option<T> {
    let mut context = TestAppContext::single();
    let handle = context.open_window(size(px(400.0), px(300.0)), |_, _| Empty);
    handle.update(&mut context, |_, window, _| work(window)).ok()
}

/// Covers QUESTION-013 and QUESTION-030: only what does not fit is cut, the longer text first, and the row fits afterwards.
#[test]
fn new_when_the_texts_do_not_fit_should_cut_the_longer_one_first() {
    // Arrange
    let theme = Theme::dark();
    let (short, long, hostile) = ("a.txt".to_owned(), "w".repeat(200), "w".repeat(100_000));
    let cases = [
        ("both fit", &short, &short, false, false),
        ("a long name", &long, &short, true, false),
        ("a long folder", &short, &long, false, true),
        ("both are long", &long, &long, true, true),
        ("a name of any length", &hostile, &short, true, false),
    ];

    for (case, text, detail, is_text_cut, is_detail_cut) in cases {
        let item = QuestionItem::new(text.clone()).with_detail(detail.clone());

        // Act
        let shown = in_window(|window| {
            let row = QuestionRowText::new(&item, px(300.0), &theme, window);
            let width = row.width(&theme);
            (row, width)
        });

        // Assert
        let (row, width) = shown.expect("the window is open");
        assert_eq!(row.text != *text, is_text_cut, "case: {case}: {row:?}");
        assert_eq!(row.detail.as_ref() != Some(detail), is_detail_cut, "case: {case}: {row:?}");
        assert_eq!(row.is_cut, is_text_cut || is_detail_cut, "case: {case}");
        assert!(width <= px(301.0), "case: {case}: {width:?}");
    }
}

/// Covers QUESTION-030: the tooltip of a cut row has all of its text, on lines that fit.
#[test]
fn full_text_in_lines_when_the_row_is_long_should_break_it_into_lines_that_fit() {
    // Arrange
    let theme = Theme::dark();
    let cases = [("w".repeat(MOST_CHARACTERS + 1), true), ("ab cd".repeat(40), true), ("w".repeat(MOST_TOOLTIP_CHARACTERS + 1), false), (String::new(), true)];

    for (text, is_complete) in cases {
        let item = QuestionItem::new(text.clone()).with_detail("folder");

        // Act
        let measured = in_window(|window| {
            let lines = full_text_in_lines(&item, px(300.0), &theme, window);
            let is_fitting = lines.split('\n').all(|line| text_width(window, &theme, line) <= px(300.0));
            (lines, is_fitting)
        });

        // Assert
        let (lines, is_fitting) = measured.expect("the window is open");
        assert!(is_fitting, "{} characters", text.len());
        let joined = lines.replace('\n', "");
        assert_eq!(joined == format!("{text}  folder"), is_complete, "{} characters", text.len());
        assert!(text.starts_with(joined.trim_end_matches("  folder")), "{} characters", text.len());
    }
}
