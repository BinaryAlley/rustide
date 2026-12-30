//! Unit tests for [`held_keys`].

use crate::held_keys;

/// Covers FILEOP-153: only Windows and macOS tell which keys are held while another program drags. Which ones are held is up to whoever sits at the computer.
#[test]
fn held_keys_when_called_should_know_them_on_windows_and_macos_only() {
    // Act
    let keys = held_keys();

    // Assert
    assert_eq!(keys.is_some(), cfg!(any(windows, target_os = "macos")));
}
