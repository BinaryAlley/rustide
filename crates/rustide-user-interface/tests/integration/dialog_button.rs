//! Integration tests for [`DialogButton`]: when a click runs its command.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window,
    div, px,
};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_theme::LogicalPixels;
use rustide_user_interface::{CommandDispatcher, DialogButton, DialogButtonRole, StatusMessage};

/// The command of the button.
const ADD: CommandId = CommandId::new("test.add");

/// The parameters of [`ADD`].
const PARAMETERS: &[CommandParameter] = &[CommandParameter { name: "name", description: "The name.", kind: ParameterKind::Text, is_required: false }];

/// A window with one button.
struct ButtonWindow {
    /// What the button gives its command.
    arguments: CommandArguments,
    /// The button's focus.
    focus_handle: FocusHandle,
}

impl Render for ButtonWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let button = DialogButton::new("Add".into(), ADD, self.arguments.clone(), DialogButtonRole::Default, self.focus_handle.clone());
        div().id("button-window").size_full().child(button)
    }
}

/// Clicks a button that gives [`ADD`] `arguments`, while the command has been registered by `register`, and returns the status bar's text after it.
///
/// # Errors
///
/// Returns [`CommandError`] when the command could not be registered.
fn click(arguments: CommandArguments, register: impl FnOnce(&mut gpui::App) -> Result<(), CommandError>) -> Result<String, CommandError> {
    let mut context = TestAppContext::single();
    context.update(register)?;
    let window = context.add_window(|_, window_context| ButtonWindow { arguments, focus_handle: window_context.focus_handle() });
    let mut visual = VisualTestContext::from_window(window.into(), &context);
    visual.run_until_parked();
    let bounds = visual.debug_bounds("dialog-button-Add");
    visual.simulate_click(bounds.map_or_default(|bounds| bounds.center()), Modifiers::default());
    Ok(context.read(StatusMessage::text).to_string())
}

/// Covers FILEOP-024 and QUESTION-025: a button without arguments follows its command's enablement. One with arguments says itself what to act on.
#[test]
fn click_when_the_command_is_disabled_should_run_it_only_with_arguments() {
    let with_name = CommandArguments::default().with("name", "Order.cs");
    let cases = [(CommandArguments::default(), true, 1), (CommandArguments::default(), false, 0), (with_name, false, 1)];

    for (arguments, is_enabled, expected) in cases {
        // Arrange
        let runs = Rc::new(Cell::new(0));
        let counted = Rc::clone(&runs);
        let case = format!("{arguments:?}, enabled: {is_enabled}");

        // Act
        click(arguments, |app| {
            let handler = Rc::new(move |_: &CommandArguments, _: &mut gpui::App| {
                counted.set(counted.get() + 1);
                Ok(())
            });
            CommandDispatcher::set_enablement(app, ADD, Rc::new(move |_| is_enabled));
            CommandDispatcher::register(app, Command::new(ADD, "Add").with_parameters(PARAMETERS), Some(handler))
        })
        .expect("the command is new");

        // Assert
        assert_eq!(runs.get(), expected, "case: {case}");
    }
}

/// Covers AGENTS.md rule 30: a button that does nothing yet says so.
#[test]
fn click_when_the_command_is_not_implemented_should_say_so() {
    // Act
    let status = click(CommandArguments::default(), |app| CommandDispatcher::register(app, Command::new(ADD, "Add").not_implemented(), None));

    // Assert
    assert_eq!(status.ok().as_deref(), Some("Add is not available in Rustide yet."));
}

/// A window with a button that the window itself presses.
struct OwnPressWindow {
    /// Whether the button is enabled.
    is_enabled: bool,
    /// How often it was pressed.
    press_count: Rc<Cell<u32>>,
    /// The button's focus.
    focus_handle: FocusHandle,
}

impl Render for OwnPressWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let press_count = Rc::clone(&self.press_count);
        let button = DialogButton::new("Add".into(), ADD, CommandArguments::default(), DialogButtonRole::Plain, self.focus_handle.clone())
            .with_size(LogicalPixels::new(106.0), LogicalPixels::new(23.0))
            .pressed_by(move |_, _| press_count.set(press_count.get() + 1))
            .enabled_when(self.is_enabled);
        div().size_full().child(button)
    }
}

/// Covers FINDFILES-004: the window says whether its button is enabled and what a press does, and how large the button is.
#[test]
fn click_when_the_window_presses_the_button_itself_should_press_it_only_while_it_is_enabled() {
    for (is_enabled, expected) in [(true, 1), (false, 0)] {
        // Arrange
        let mut context = TestAppContext::single();
        let press_count = Rc::new(Cell::new(0));
        let runs = Rc::new(Cell::new(0));
        let counted = Rc::clone(&runs);
        context.update(|app| {
            let handler = Rc::new(move |_: &CommandArguments, _: &mut gpui::App| {
                counted.set(counted.get() + 1);
                Ok(())
            });
            CommandDispatcher::register(app, Command::new(ADD, "Add"), Some(handler)).expect("the command is new");
        });
        let pressed = Rc::clone(&press_count);
        let (_, window) =
            context.add_window_view(move |_, view_context| OwnPressWindow { is_enabled, press_count: pressed, focus_handle: view_context.focus_handle() });
        let bounds = window.debug_bounds("dialog-button-Add").expect("the button is drawn");

        // Act
        window.simulate_click(bounds.center(), Modifiers::default());

        // Assert
        assert_eq!((press_count.get(), runs.get()), (expected, 0), "enabled: {is_enabled}");
        assert_eq!((bounds.size.width, bounds.size.height), (px(106.0), px(23.0)));
    }
}
