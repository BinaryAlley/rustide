//! Unit tests for the labels of the clipboard history's list (specs/shell/menu-bar.md, MENUBAR-060).

use super::{LABEL_LENGTH, label_of};

/// Covers MENUBAR-060: a row shows the text as one line, with each stretch of white space as one space.
#[test]
fn label_of_when_the_text_has_lines_should_draw_white_space_together() {
    for (text, expected) in [("one", "one"), ("  one\r\n\t two\n", "one two"), (" \n\t ", "(white space)"), ("(white space)", "(white space)")] {
        // Act
        let label = label_of(text);

        // Assert
        assert_eq!(label, expected, "case: {text:?}");
    }
}

/// Covers MENUBAR-060: a text of the longest length is there as a whole, and a longer one ends with an ellipsis.
#[test]
fn label_of_when_the_text_is_long_should_cut_it_with_an_ellipsis() {
    // Arrange
    let longest = "é".repeat(LABEL_LENGTH);
    let words = format!("{} two", "a".repeat(LABEL_LENGTH - 1));

    // Act
    let labels = [label_of(&longest), label_of(&format!("{longest}é")), label_of(&words)];

    // Assert
    assert_eq!(labels, [longest.clone(), format!("{longest}…"), format!("{}…", "a".repeat(LABEL_LENGTH - 1))]);
}
