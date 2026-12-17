//! Integration tests for [`rustide_platform::hide_console_window`].

use std::process::{Command, Stdio};

use rustide_platform::hide_console_window;

#[test]
fn hide_console_window_when_applied_should_still_let_the_command_run() {
    // Arrange
    let mut command = Command::new(env!("CARGO"));
    command.arg("--version").stdout(Stdio::null()).stderr(Stdio::null());
    hide_console_window(&mut command);

    // Act
    let status = command.status();

    // Assert
    assert!(status.is_ok_and(|status| status.success()));
}
