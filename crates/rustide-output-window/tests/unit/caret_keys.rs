//! Unit tests for [`text_key`].

use gpui::Keystroke;
use rustide_editor::{DisplayRow, Movement};

use crate::caret_keys::{TextKey, VisibleRows, text_key};

/// The rows on the screen.
const VISIBLE: VisibleRows = VisibleRows { first: 20, count: 10 };

/// Returns what the key written as `text`, such as `ctrl-left`, does, with Shift as well when `is_shifted` holds.
fn key(text: &'static str, is_shifted: bool) -> Option<TextKey> {
    let mut keystroke = Keystroke::parse(text).ok()?;
    keystroke.modifiers.shift |= is_shifted;
    text_key(&keystroke, VISIBLE)
}

/// Covers OUTPUT-030: the keys of the editor for moving, and with Shift for selecting.
#[test]
fn text_key_when_a_key_moves_the_caret_should_say_where_to() {
    let cases = [
        ("left", Movement::Left),
        ("ctrl-left", Movement::WordLeft),
        ("right", Movement::Right),
        ("ctrl-right", Movement::WordRight),
        ("up", Movement::Up),
        ("down", Movement::Down),
        ("pageup", Movement::PageUp(9)),
        ("pagedown", Movement::PageDown(9)),
        ("ctrl-pageup", Movement::Row(DisplayRow::new(20))),
        ("ctrl-pagedown", Movement::Row(DisplayRow::new(29))),
        ("home", Movement::LineStart),
        ("ctrl-home", Movement::DocumentStart),
        ("end", Movement::LineEnd),
        ("ctrl-end", Movement::DocumentEnd),
    ];
    for (text, movement) in cases {
        // Act
        let found = [false, true].map(|is_shifted| key(text, is_shifted));

        // Assert
        assert_eq!(found, [false, true].map(|extends| Some(TextKey::Move { movement, extends })), "key: {text}");
    }
}

/// Covers OUTPUT-030 and OUTPUT-050: scrolling by a row, Enter, and the keys that do nothing here.
#[test]
fn text_key_when_a_key_does_not_move_the_caret_should_say_so() {
    let scroll = [("ctrl-up", -1), ("ctrl-down", 1)].map(|(text, rows)| (text, Some(TextKey::Scroll(rows))));
    let nothing = ["a", "ctrl-enter", "shift-enter", "alt-left", "cmd-left", "ctrl-shift-up", "delete", "backspace", "tab", "ctrl-v"].map(|text| (text, None));
    for (text, expected) in scroll.into_iter().chain([("enter", Some(TextKey::Open))]).chain(nothing) {
        // Act
        let found = key(text, false);

        // Assert
        assert_eq!(found, expected, "key: {text}");
    }
}

/// A window so low that it shows one row only still moves by one.
#[test]
fn text_key_when_one_row_is_visible_should_page_by_one() {
    // Arrange
    let keystroke = Keystroke::parse("pagedown").expect("the key is written right");

    // Act
    let found = text_key(&keystroke, VisibleRows { first: 0, count: 1 });

    // Assert
    assert_eq!(found, Some(TextKey::Move { movement: Movement::PageDown(1), extends: false }));
}
