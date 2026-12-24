//! Unit tests for [`ToolbarOverflow`].

use gpui::TestAppContext;
use rustide_commands::CommandId;
use serde_json::json;

use crate::ToolbarOverflow;

/// Covers SETOOL-022 and AGENTS.md rule 30: there is no bar to open while the toolbar shows everything, and the command says so.
#[test]
fn open_when_nothing_is_left_out_should_fail_and_stay_closed() {
    // Arrange
    let context = TestAppContext::single();
    let overflow = context.update(|app| ToolbarOverflow::create(CommandId::new("test.more"), CommandId::new("test.close-more"), app));

    // Act
    let outcome = context.update(|app| overflow.update(app, ToolbarOverflow::open));

    // Assert
    assert!(outcome.is_err(), "{outcome:?}");
    assert_eq!(context.read(|app| overflow.read(app).state()), json!({ "leftOut": [], "isOpen": false }));
}

/// Covers SETOOL-022: the bar is open from the one command to the other, and closes when nothing is left out any more.
#[test]
fn close_when_the_bar_is_open_should_close_it() {
    for way in ["the command", "enough room"] {
        // Arrange
        let context = TestAppContext::single();
        let overflow = context.update(|app| ToolbarOverflow::create(CommandId::new("test.more"), CommandId::new("test.close-more"), app));
        let opened = context.update(|app| {
            overflow.update(app, |this, overflow_context| {
                this.set_left_out(vec![CommandId::new("test.button")]);
                this.open(overflow_context).map(|()| this.state())
            })
        });

        // Act
        let closed = context.update(|app| {
            overflow.update(app, |this, overflow_context| {
                match way {
                    "the command" => this.close(overflow_context),
                    _ => this.set_left_out(Vec::new()),
                }
                this.is_open
            })
        });

        // Assert
        assert_eq!(opened, Ok(json!({ "leftOut": ["test.button"], "isOpen": true })), "way: {way}");
        assert!(!closed, "way: {way}");
    }
}
