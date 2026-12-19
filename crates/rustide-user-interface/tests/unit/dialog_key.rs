//! Unit tests for what keys and the focus do in every dialog.

use gpui::{Empty, FocusHandle, KeyDownEvent, Keystroke, Modifiers, TestAppContext, px, size};

use crate::{DialogKey, move_focus};

/// Covers QUESTION-025 and QUESTION-026: a key that is held down closes no dialog, but moves the focus, and a shortcut is no key of the dialog.
#[test]
fn of_when_a_key_is_pressed_should_say_what_it_means_in_a_dialog() {
    // Arrange
    let (plain, shift, control) = (Modifiers::none(), Modifiers::shift(), Modifiers::control());
    let alt = Modifiers { alt: true, ..plain };
    let cases = [
        ("enter", plain, false, Some(DialogKey::Confirm)),
        ("space", plain, false, Some(DialogKey::Press)),
        ("escape", plain, false, Some(DialogKey::GiveUp)),
        ("tab", plain, false, Some(DialogKey::NextControl)),
        ("tab", shift, false, Some(DialogKey::PreviousControl)),
        ("tab", plain, true, Some(DialogKey::NextControl)),
        ("enter", plain, true, None),
        ("space", plain, true, None),
        ("escape", plain, true, None),
        ("enter", control, false, None),
        ("enter", shift, false, None),
        ("escape", alt, false, None),
        ("tab", control, false, None),
        ("left", plain, false, None),
        ("a", plain, false, None),
    ];

    for (key, modifiers, is_held, expected) in cases {
        let keystroke = Keystroke { key: key.to_owned(), modifiers, key_char: None };

        // Act
        let meaning = DialogKey::of(&KeyDownEvent { keystroke, is_held, prefer_character_input: false });

        // Assert
        assert_eq!(meaning, expected, "{key} with {modifiers:?}, held: {is_held}");
    }
}

/// Covers QUESTION-025: the focus goes around, and comes back when a press beside the controls has taken it away.
#[test]
fn move_focus_when_called_should_go_around_the_controls() {
    // Arrange
    let cases = [
        (Some(0), true, Some(1)),
        (Some(2), true, Some(0)),
        (Some(1), false, Some(0)),
        (Some(0), false, Some(2)),
        (None, true, Some(0)),
        (None, false, Some(2)),
    ];

    for (focused, is_forward, expected) in cases {
        let mut context = TestAppContext::single();
        let window = context.open_window(size(px(100.0), px(100.0)), |_, _| Empty);
        let controls: Vec<FocusHandle> = context.update(|app| (0..3).map(|_| app.focus_handle()).collect());

        // Act
        let reached = window.update(&mut context, |_, window, window_context| {
            if let Some(control) = focused.and_then(|index: usize| controls.get(index)) {
                window.focus(control, window_context);
            }
            move_focus(&controls, is_forward, window, window_context);
            controls.iter().position(|control| control.is_focused(window))
        });

        // Assert
        assert_eq!(reached.ok().flatten(), expected, "from {focused:?}, forward: {is_forward}");
    }
}
