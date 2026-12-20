//! Integration tests for the implemented mark of a toolbar button that opens a menu (NOTDONE-002, NOTDONE-005).

use std::rc::Rc;

use gpui::TestAppContext;
use rustide_commands::{Command, CommandArguments, CommandId, MenuItem};
use rustide_user_interface::{CommandDispatcher, ToolbarButton, ToolbarItem, toolbar_state};
use serde_json::json;

/// Covers NOTDONE-002 and NOTDONE-005: a button that opens a menu counts as implemented while at least one row of its menu is implemented, and those rows
/// work; with only rows that do nothing yet it is not.
#[test]
fn toolbar_state_when_a_menu_button_has_working_rows_should_mark_it_and_its_rows_implemented() {
    // Arrange
    let context = TestAppContext::single();
    let done = CommandId::new("test.menu.done");
    let later = CommandId::new("test.menu.later");
    let menu = CommandId::new("test.menu");

    // Act
    let (with_working_row, pending_only) = context.update(|app| {
        CommandDispatcher::register(app, Command::new(done, "Done"), Some(Rc::new(|_: &CommandArguments, _: &mut gpui::App| Ok(()))))
            .expect("the command registers");
        CommandDispatcher::register_placeholder(app, Command::new(later, "Later")).expect("the placeholder registers");
        let button = |rows: Vec<MenuItem>| {
            let toolbar = ToolbarItem::Button(ToolbarButton::new(menu, "additional-operations", "More").with_menu(rows));
            toolbar_state(&[toolbar], app)
        };
        let mixed = button(vec![MenuItem::Command(later), MenuItem::Separator, MenuItem::Command(done)]);
        let only_placeholder = button(vec![MenuItem::Command(later)]);
        (mixed, only_placeholder)
    });

    // Assert
    assert_eq!(with_working_row.pointer("/0/isImplemented"), Some(&json!(true)), "{with_working_row}");
    assert_eq!(with_working_row.pointer("/0/dropDown/rows/2/isImplemented"), Some(&json!(true)), "{with_working_row}");
    assert_eq!(with_working_row.pointer("/0/dropDown/rows/0/isImplemented"), Some(&json!(false)), "{with_working_row}");
    assert_eq!(pending_only.pointer("/0/isImplemented"), Some(&json!(false)), "{pending_only}");
}
