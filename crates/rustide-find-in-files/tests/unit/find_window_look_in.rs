//! Unit tests for what completes the text in the box Look in.

use super::rest_after;

/// Covers FINDFILES-082: only a beginning is completed, in any case, also with letters that take another number of bytes than the typed ones.
#[test]
fn rest_after_when_the_text_is_a_beginning_should_tell_where_the_rest_begins() {
    let cases = [
        ("", "Entire solution", Some(0)),
        ("eNT", "Entire solution", Some(3)),
        ("Entire solution", "Entire solution", Some(15)),
        ("Entire solutions", "Entire solution", None),
        ("solution", "Entire solution", None),
        ("k", "\u{212a}elvin", Some(3)),
        ("gr\u{c4}", "/gr\u{e4}ser", None),
        ("GR\u{c4}", "gr\u{e4}ser", Some(4)),
    ];
    for (typed, label, expected) in cases {
        // Act
        let rest = rest_after(typed, label);

        // Assert
        assert_eq!(rest, expected, "{typed:?} in {label:?}");
    }
}
