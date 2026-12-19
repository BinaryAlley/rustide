//! Integration tests for the message of the status bar: whatever a feature says, it is one line.

use gpui::{App, px};
use rustide_user_interface::StatusMessage;
use serde_json::json;

use crate::status_bar_shell::StatusBarShell;

/// What a tool reports can have several lines. The bar shows them in one, and agents read them as they are.
#[test]
fn render_when_the_message_has_line_breaks_should_draw_one_line_and_keep_them_in_the_state() {
    // Arrange
    let mut status_bar = StatusBarShell::new(|_: &App| Vec::new(), |_: &App| Vec::new()).expect("the shell can be set up");
    let in_one_line = status_bar.window.debug_bounds("status-bar-message").expect("the message is drawn");
    let message = "The file could not be saved:\r\nit is read-only\n";

    // Act
    status_bar.shell.context.update(|app| StatusMessage::set(app, message));
    status_bar.window.run_until_parked();

    // Assert
    let drawn = status_bar.window.debug_bounds("status-bar-message").expect("the message is drawn");
    assert_eq!((drawn.top(), drawn.size.height), (in_one_line.top(), in_one_line.size.height));
    assert!(drawn.size.width > in_one_line.size.width + px(1.0), "{drawn:?}");
    assert_eq!(status_bar.state(), json!({ "text": message }));
}
