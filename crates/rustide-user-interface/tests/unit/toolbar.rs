//! Unit tests for the toolbar's buttons and separators.

use std::{cell::Cell, rc::Rc};

use gpui::{Context, InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _, Render, Styled as _, TestAppContext, Window, div};
use rustide_commands::{Command, CommandId};
use serde_json::json;

use crate::{CommandDispatcher, CommandHandler, ToolbarButton, ToolbarItem, toolbar_state};

/// What a toolbar button is drawn in, such as a tool window, which is told of the presses that reach it.
struct ButtonOwner {
    /// The button.
    button: ToolbarButton,
    /// How many presses reached the owner.
    press_count: Rc<Cell<usize>>,
}

impl Render for ButtonOwner {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let press_count = Rc::clone(&self.press_count);
        div().flex().on_mouse_down(MouseButton::Left, move |_, _, _| press_count.set(press_count.get() + 1)).child(self.button.clone())
    }
}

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

/// Covers SETOOL-018: the button works as usual, and only whoever it is in is not told of the press, also while the button is disabled.
#[test]
fn keeping_focus_when_the_button_is_clicked_should_run_its_command_without_telling_its_owner() {
    let cases = [("an ordinary button", false, true, (1, 1)), ("one that keeps the focus", true, true, (1, 0)), ("a disabled one", true, false, (0, 0))];

    for (case, keeps_focus, is_enabled, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (run_count, press_count) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let handler_count = Rc::clone(&run_count);
        let handler: CommandHandler = Rc::new(move |_, _| {
            handler_count.set(handler_count.get() + 1);
            Ok(())
        });
        let command = CommandId::new("test.command");
        context.update(|app| {
            CommandDispatcher::register(app, Command::new(command, "Back"), Some(handler)).expect("the id is new");
            CommandDispatcher::set_enablement(app, command, Rc::new(move |_| is_enabled));
        });
        let plain = ToolbarButton::new(command, "navigate-backward", "Back");
        let button = if keeps_focus { plain.keeping_focus() } else { plain };
        let owner = ButtonOwner { button, press_count: Rc::clone(&press_count) };
        let (_view, window) = context.add_window_view(|_, _| owner);
        let position = window.debug_bounds("test.command-button").expect("the button is drawn").center();

        // Act
        window.simulate_click(position, Modifiers::none());

        // Assert
        assert_eq!((run_count.get(), press_count.get()), expected, "case: {case}");
    }
}
