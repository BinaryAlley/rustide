//! Unit tests of which records of a console are a pressed key.

use windows_sys::Win32::{
    System::Console::{INPUT_RECORD, INPUT_RECORD_0, KEY_EVENT, KEY_EVENT_RECORD, MOUSE_EVENT},
    UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE, VK_F1, VK_RETURN, VK_SPACE},
};

use super::{CHANGING_KEYS, is_pressed_key};

/// Returns the record of a kind `event` that says of `key` that it goes down, or up.
fn record(event: u32, key: VIRTUAL_KEY, is_down: bool) -> INPUT_RECORD {
    let key_event = KEY_EVENT_RECORD { bKeyDown: i32::from(is_down), wRepeatCount: 1, wVirtualKeyCode: key, ..KEY_EVENT_RECORD::default() };
    INPUT_RECORD { EventType: u16::try_from(event).expect("the kinds are small numbers"), Event: INPUT_RECORD_0 { KeyEvent: key_event } }
}

/// Covers DEBUGRUN-142: any key counts when it goes down, but none that only changes others, and nothing that is no key.
#[test]
fn is_pressed_key_when_given_a_record_should_hold_for_every_key_that_does_something_by_itself() {
    // Arrange
    let letter = VIRTUAL_KEY::from(b'A');
    // Text that is pasted, or typed with an input method, has no key.
    let without_key = 0;

    // Act and assert
    for key in [letter, VK_RETURN, VK_SPACE, VK_ESCAPE, VK_F1, without_key] {
        assert!(is_pressed_key(&record(KEY_EVENT, key, true)), "key: {key}");
        assert!(!is_pressed_key(&record(KEY_EVENT, key, false)), "key: {key}: letting go counts");
    }
    for key in CHANGING_KEYS {
        assert!(!is_pressed_key(&record(KEY_EVENT, key, true)), "key: {key}");
    }
    assert!(!is_pressed_key(&record(MOUSE_EVENT, letter, true)));
}
