//! Unit tests for [`is_context_menu_key`].

use gpui::Keystroke;

use super::is_context_menu_key;

/// Covers DEBUGRUN-118: Shift+F10 and the menu key ask for the context menu, and neither does with other keys held.
#[test]
fn is_context_menu_key_when_other_keys_are_held_should_be_false() {
    for (keys, expected) in
        [("shift-f10", true), ("menu", true), ("f10", false), ("ctrl-shift-f10", false), ("alt-shift-f10", false), ("ctrl-menu", false), ("a", false)]
    {
        // Arrange
        let keystroke = Keystroke::parse(keys).expect("the keys can be read");

        // Act
        let is_asking = is_context_menu_key(&keystroke);

        // Assert
        assert_eq!(is_asking, expected, "keys: {keys}");
    }
}
