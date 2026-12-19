//! Unit tests for turning shortcut texts into keystrokes.

use crate::shortcut_keystrokes;

#[test]
fn shortcut_keystrokes_when_text_is_a_shortcut_should_return_its_keystrokes() {
    // Arrange
    let cases = [
        ("Ctrl+Shift+O", "ctrl-shift-o"),
        ("Ctrl+Shift+Alt+O", "ctrl-shift-alt-o"),
        ("Shift+Alt+O", "shift-alt-o"),
        ("Ctrl+O", "ctrl-o"),
        ("Alt+F4", "alt-f4"),
        ("F6", "f6"),
        ("F2", "f2"),
        ("Del", "delete"),
        ("Alt+Enter", "alt-enter"),
        ("Ctrl+Left Arrow", "ctrl-left"),
        ("Ctrl+;", "ctrl-;"),
        ("Ctrl+[, S", "ctrl-[ s"),
        ("Ctrl+[, P", "ctrl-[ p"),
        ("Alt+-", "alt--"),
        ("Shift+Esc", "shift-escape"),
        ("Ctrl+Shift+Page Down", "ctrl-shift-pagedown"),
        ("Page Up", "pageup"),
        ("Alt+PgUp", "alt-pageup"),
        ("Alt+PgDn", "alt-pagedown"),
        ("Ctrl+Shift+Bkspce", "ctrl-shift-backspace"),
        ("Ctrl+Ins", "ctrl-insert"),
        ("Ctrl+Break", if cfg!(windows) { "ctrl-\u{3}" } else { "ctrl-break" }),
        ("Ctrl+M, Ctrl+M", "ctrl-m ctrl-m"),
    ];

    for (text, expected) in cases {
        // Act
        let keystrokes = shortcut_keystrokes(text);

        // Assert
        assert_eq!(keystrokes.as_deref(), Some(expected), "case: {text}");
    }
}

#[test]
fn shortcut_keystrokes_when_text_is_not_a_shortcut_should_return_none() {
    // Arrange
    let cases = ["", "Ctrl+", "Ctrl+Unknown Key", "F99", "Shift+ ", "Ctrl+[, "];

    for text in cases {
        // Act
        let keystrokes = shortcut_keystrokes(text);

        // Assert
        assert_eq!(keystrokes, None, "case: {text:?}");
    }
}
