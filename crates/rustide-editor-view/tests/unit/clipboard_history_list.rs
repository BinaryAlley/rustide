//! Unit tests for the texts of the clipboard history's list (specs/shell/menu-bar.md, MENUBAR-060).

use super::{LABEL_LENGTH, LINE_LENGTH, MOST_LINES, label_of, whole_lines_of};

/// Covers MENUBAR-060: a row shows the text on one line, with white space as raised dots and without its line breaks.
#[test]
fn label_of_when_the_text_has_lines_should_leave_the_line_breaks_out() {
    let cases = [
        ("one", "one"),
        ("  one\r\n\t two\n", "\u{b7}\u{b7}one\u{b7}\u{b7}two"),
        (" ", "\u{b7}"),
        ("\r\n\n\u{2028}", "(white space)"),
        ("(white space)", "(white\u{b7}space)"),
    ];
    for (text, expected) in cases {
        // Act
        let label = label_of(text);

        // Assert
        assert_eq!(label, expected, "case: {text:?}");
    }
}

/// Covers MENUBAR-060: a text of the longest length is there as a whole, and a longer one ends with three dots. Line breaks do not count.
#[test]
fn label_of_when_the_text_is_long_should_cut_it() {
    // Arrange
    let longest = "\u{e9}".repeat(LABEL_LENGTH);

    // Act
    let labels = [label_of(&format!("{longest}\n")), label_of(&format!("{longest}\n\u{e9}"))];

    // Assert
    assert_eq!(labels, [longest.clone(), format!("{longest} ...")]);
}

/// Covers MENUBAR-060: the box beside the list has every line of the text, the empty ones too, and a line that is too long is cut.
#[test]
fn whole_lines_of_when_the_text_has_lines_should_be_those_lines() {
    // Arrange
    let longest = "\u{e9}".repeat(LINE_LENGTH);

    // Act
    let lines = whole_lines_of(&format!("a b\r\n\n{longest}\n{longest}x\n"));

    // Assert
    assert_eq!(lines, ["a\u{b7}b".to_owned(), String::new(), longest.clone(), format!("{longest} ...")]);
}

/// Covers MENUBAR-060: of a text with too many lines the first ones are shown, and dots below them.
#[test]
fn whole_lines_of_when_there_are_too_many_lines_should_say_that_there_are_more() {
    for (count, has_more) in [(MOST_LINES, false), (MOST_LINES + 1, true)] {
        // Act
        let lines = whole_lines_of(&"line\n".repeat(count));

        // Assert
        let dots = lines.iter().filter(|line| *line == "...").count();
        assert_eq!((lines.len(), dots), (MOST_LINES + usize::from(has_more), usize::from(has_more)), "lines: {count}");
    }
}
