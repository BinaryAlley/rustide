//! Unit tests for the toolbar's buttons and separators.

use std::rc::Rc;

use gpui::TestAppContext;
use rustide_commands::{Command, CommandId};
use serde_json::json;

use crate::{CommandDispatcher, CommandHandler, ToolbarButton, ToolbarItem, toolbar_state};

/// Covers FILECMD-041 and NOTDONE-006.
#[test]
fn toolbar_state_when_called_should_list_the_entries_in_order_with_whether_each_button_is_implemented_and_enabled() {
    // Arrange
    let context = TestAppContext::single();
    let implemented = CommandId::new("test.implemented");
    let not_implemented = CommandId::new("test.not-implemented");
    let disabled = CommandId::new("test.disabled");
    context
        .update(|app| {
            let handler: CommandHandler = Rc::new(|_, _| Ok(()));
            CommandDispatcher::register(app, Command::new(implemented, "Implemented"), Some(Rc::clone(&handler)))?;
            CommandDispatcher::register(app, Command::new(disabled, "Disabled"), Some(handler))?;
            CommandDispatcher::set_enablement(app, disabled, Rc::new(|_| false));
            CommandDispatcher::register(app, Command::new(not_implemented, "Not Implemented").not_implemented(), None)
        })
        .expect("the ids are new");
    let items = [
        ToolbarItem::Button(ToolbarButton::new(implemented, "collapse-all", "Collapse All")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(not_implemented, "wrench", "Properties").with_drop_down()),
        ToolbarItem::Button(ToolbarButton::new(disabled, "collapse-all", "Forward")),
    ];

    // Act
    let state = context.read(|app| toolbar_state(&items, app));

    // Assert
    assert_eq!(
        state,
        json!([
            { "kind": "button", "command": "test.implemented", "tooltip": "Collapse All", "isImplemented": true, "isEnabled": true },
            { "kind": "separator" },
            { "kind": "button", "command": "test.not-implemented", "tooltip": "Properties", "isImplemented": false, "isEnabled": true },
            { "kind": "button", "command": "test.disabled", "tooltip": "Forward", "isImplemented": true, "isEnabled": false },
        ])
    );
}

#[test]
fn toolbar_state_when_the_toolbar_is_empty_should_return_an_empty_list() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let state = context.read(|app| toolbar_state(&[], app));

    // Assert
    assert_eq!(state, json!([]));
}

#[test]
fn drop_down_command_when_the_button_is_a_split_button_should_return_the_command_of_its_drop_down_part() {
    // Arrange
    let command = CommandId::new("test.command");
    let list = CommandId::new("test.list");
    let cases = [
        ("a split button", ToolbarButton::new(command, "navigate-backward", "Back").with_drop_down_command(list), Some(list)),
        ("a button with a drop-down arrow", ToolbarButton::new(command, "wrench", "Properties").with_drop_down(), None),
        ("a plain button", ToolbarButton::new(command, "collapse-all", "Collapse All"), None),
    ];

    for (case, button, expected) in cases {
        // Act
        let drop_down = button.drop_down_command();

        // Assert
        assert_eq!(drop_down, expected, "case: {case}");
    }
}
