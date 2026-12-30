//! Unit tests for [`FileDragKeys`].

use gpui::{Modifiers, TestAppContext};
use rustide_platform::HeldKeys;

use crate::FileDragKeys;

/// Covers FILEOP-153: the system's keys count where it tells them, and otherwise those of the event.
#[test]
fn held_when_a_reader_knows_the_keys_should_return_those() {
    // Arrange
    let context = TestAppContext::single();
    let copy_keys = context.update(|app| Modifiers::secondary_key(app));
    let both = Modifiers { shift: true, ..copy_keys };
    let held = |is_command_held, is_shift_held| Some(HeldKeys { is_command_held, is_shift_held });
    let cases = [(held(false, false), Modifiers::none()), (held(true, false), copy_keys), (held(true, true), both), (None, Modifiers::alt())];
    let without_a_reader = context.update(|app| FileDragKeys::held(app, Modifiers::alt()));

    for (keys, expected) in cases {
        // Act
        let modifiers = context.update(|app| {
            FileDragKeys::use_reader(app, move || keys);
            FileDragKeys::held(app, Modifiers::alt())
        });

        // Assert
        assert_eq!(modifiers, expected, "{keys:?}");
    }
    assert_eq!(without_a_reader, Modifiers::alt());
}
