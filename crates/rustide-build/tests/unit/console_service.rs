//! Unit tests for the variables of a console window (DEBUGRUN-182).

use std::collections::BTreeMap;

use rustide_debug_console::{HOOK_SEPARATOR, STARTUP_HOOKS_VARIABLE};

use crate::console_service::with_own_hooks;

/// Covers DEBUGRUN-182: the hooks that the launch settings name run behind that of the window, which stays alone without any.
#[test]
fn with_own_hooks_when_the_program_has_hooks_should_put_them_behind_that_of_the_window() {
    let cases = [(None, "window.dll".to_owned()), (Some(""), "window.dll".to_owned()), (Some("own.dll"), format!("window.dll{HOOK_SEPARATOR}own.dll"))];
    for (own_hooks, expected) in cases {
        // Arrange
        let of_window = BTreeMap::from([(STARTUP_HOOKS_VARIABLE.to_owned(), "window.dll".to_owned()), ("PIPE".to_owned(), "the-pipe".to_owned())]);

        // Act
        let environment = with_own_hooks(of_window, own_hooks);

        // Assert
        let expected = BTreeMap::from([(STARTUP_HOOKS_VARIABLE.to_owned(), expected), ("PIPE".to_owned(), "the-pipe".to_owned())]);
        assert_eq!(environment, expected, "hooks of the program: {own_hooks:?}");
    }
}

/// Covers DEBUGRUN-182: a window without a hook of its own leaves those of the program alone.
#[test]
fn with_own_hooks_when_the_window_has_no_hook_should_add_nothing() {
    // Act
    let environment = with_own_hooks(BTreeMap::new(), Some("own.dll"));

    // Assert
    assert_eq!(environment, BTreeMap::new());
}
