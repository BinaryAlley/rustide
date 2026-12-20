//! Unit tests for [`TextWrapping`] and for how tabs are shown.

use gpui::{TestAppContext, font, px};

use super::{TextWrapping, offset_of_shown, shown_offset, shown_text};

/// Returns how many bytes of `line` fit in a row with room for `columns` characters.
fn fitting(line: &str, columns: f32) -> usize {
    let context = TestAppContext::single();
    context.read(|app| {
        let (text_system, text_font) = (app.text_system(), font("any"));
        let character = text_system.layout_width(text_system.resolve_font(&text_font), px(10.0), 'm');
        // A little more than the characters take, so that rounding does not matter.
        TextWrapping { font: text_font, font_size: px(10.0), width: character * (columns + 0.1) }.row_length(app)(line)
    })
}

#[test]
fn row_length_when_a_line_is_too_long_should_end_the_row_between_words() {
    let long_word = "x".repeat(500);
    let cases = [
        ("all of it fits", "one two", 10.0, 7),
        ("the next word does not fit", "one two three", 9.0, 8),
        ("only the space after a word does not fit", "one two three", 7.0, 8),
        ("several spaces do not fit", "one two    three", 7.0, 11),
        ("a word is too long", "abcdefgh", 5.0, 5),
        ("a word is too long after another", "ab cdefghijk", 5.0, 3),
        ("a tab fits", "ab\tcdef", 8.0, 3),
        ("a tab does not fit", "ab\tcdef", 4.0, 3),
        ("only blanks", "    \t  ", 3.0, 7),
        ("a tab is wider than the row", "\ta", 2.0, 1),
        ("letters without spaces between them", "\u{4e00}\u{4e01}\u{4e02}\u{4e03}", 2.0, 6),
        ("more than is looked at first", &long_word, 300.0, 300),
    ];
    for (case, line, columns, expected) in cases {
        // Act
        let length = fitting(line, columns);

        // Assert
        assert_eq!(length, expected, "case: {case}");
    }
}

#[test]
fn shown_offset_when_a_text_has_tabs_should_count_each_as_four_spaces() {
    // Arrange
    let text = "a\t\u{e9}\tb";
    let offsets = [0, 1, 2, 4, 5, 6];

    // Act
    let shown = offsets.map(|offset| shown_offset(text, offset));
    let back = shown.map(|offset| offset_of_shown(text, offset));
    let inside_tab = [2, 3, 4].map(|offset| offset_of_shown(text, offset));

    // Assert
    assert_eq!(shown_text(text), "a    \u{e9}    b");
    assert_eq!(shown, [0, 1, 5, 7, 11, 12]);
    assert_eq!(back, offsets);
    assert_eq!(inside_tab, [1, 1, 1], "a place inside a tab is the tab's");
}
