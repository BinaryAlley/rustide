//! Unit tests for the pieces in which the text of a row is drawn.

use gpui::{Hsla, TextRun, font};
use rustide_editor::InvisibleCharacters;

use super::{TextOrder, pieces_in_order, runs_within};

/// Covers INVISCHAR-012: each run of letters written from right to left is a piece of its own, so what is between two of them, such as an operator, stays
/// there.
#[test]
fn pieces_in_order_when_letters_go_from_right_to_left_should_part_them_from_the_code_around() {
    let cases = [
        ("an empty text", "", vec![]),
        ("plain code", "a < b;", vec!["a < b;"]),
        ("letters of other scripts that go from left to right", "é = 漢字 + 𝄞;", vec!["é = 漢字 + 𝄞;"]),
        ("a comparison of two Hebrew names", "אב < גד", vec!["אב", " < ", "גד"]),
        ("Arabic letters with digits of that script", "x = \"سلام١٢\";", vec!["x = \"", "سلام١٢", "\";"]),
        ("the letters at both ends", "א;ב", vec!["א", ";", "ב"]),
        ("letters of a script beyond four digits", "a\u{10900}\u{1e900}b", vec!["a", "\u{10900}\u{1e900}", "b"]),
        ("the code that stands for a control character", "אU+202Eב", vec!["א", "U+202E", "ב"]),
    ];
    for (case, text, expected) in cases {
        // Act
        let pieces: Vec<&str> = pieces_in_order(text).into_iter().filter_map(|piece| text.get(piece)).collect();

        // Assert
        assert_eq!(pieces, expected, "case: {case}");
        assert_eq!(pieces.concat(), text, "case: {case}");
    }
}

/// Covers INVISCHAR-012 and INVISCHAR-013: with the setting off a row is one piece, whose letters decide the order.
#[test]
fn pieces_when_the_setting_is_off_should_leave_the_row_whole() {
    // Arrange
    let text = "a \u{5d0}";
    let order = |is_on| TextOrder::of(InvisibleCharacters { should_show_bidirectional_controls: is_on, ..InvisibleCharacters::default() });

    // Act
    let (on, off, empty) = (order(true).pieces(text), order(false).pieces(text), order(false).pieces(""));

    // Assert
    assert_eq!((on, off, empty), (vec![0..2, 2..4], vec![0..4; 1], vec![]));
}

/// Covers INVISCHAR-012: a piece keeps the colors that its letters have in the row.
#[test]
fn runs_within_when_a_piece_begins_inside_a_run_should_keep_its_part_of_it() {
    // Arrange
    let run = |length, color| TextRun { len: length, font: font("any"), color, background_color: None, underline: None, strikethrough: None };
    let runs = [run(3, Hsla::red()), run(2, Hsla::blue()), run(4, Hsla::green())];

    // Act
    let within = [0..9, 1..4, 5..6].map(|piece| runs_within(&runs, &piece).into_iter().map(|part| (part.len, part.color)).collect::<Vec<_>>());

    // Assert
    let expected = [vec![(3, Hsla::red()), (2, Hsla::blue()), (4, Hsla::green())], vec![(2, Hsla::red()), (1, Hsla::blue())], vec![(1, Hsla::green())]];
    assert_eq!(within, expected);
}
