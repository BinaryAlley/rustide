//! Unit tests for binding command shortcuts to keys.

use std::{cell::Cell, rc::Rc};

use gpui::{Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div};
use rustide_commands::{Command, CommandArguments, CommandId};

use crate::{CommandDispatcher, CommandHandler, RunCommandAction, install_key_bindings};

/// A view that runs [`RunCommandAction`] like the main window, with an inner element in the `Inner` key context.
struct KeyTarget {
    /// The focus of the inner element.
    inner_focus: FocusHandle,
}

impl Render for KeyTarget {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_action(|action: &RunCommandAction, _, app| {
                let _outcome = CommandDispatcher::run(action.command, &CommandArguments::default(), app);
            })
            .child(div().key_context("Inner").track_focus(&self.inner_focus).size_full())
    }
}

/// A view whose focused element is in both the `Inner` and the `Narrow` key contexts.
struct NarrowKeyTarget {
    /// The focus of the inner element.
    inner_focus: FocusHandle,
}

impl Render for NarrowKeyTarget {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_action(|action: &RunCommandAction, _, app| {
                let _outcome = CommandDispatcher::run(action.command, &CommandArguments::default(), app);
            })
            .child(div().key_context("Inner Narrow").track_focus(&self.inner_focus).size_full())
    }
}

/// Registers a command with `shortcut`, valid in `context` when given, that counts its runs in `calls`.
fn register_counted(app: &mut gpui::App, id: CommandId, shortcut: &'static str, context: Option<&'static str>, calls: &Rc<Cell<u32>>) {
    let handler_calls = Rc::clone(calls);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_calls.set(handler_calls.get() + 1);
        Ok(())
    });
    let mut command = Command::new(id, "Counted").with_shortcut(shortcut);
    if let Some(context) = context {
        command = command.with_shortcut_context(context);
    }
    if let Err(error) = CommandDispatcher::register(app, command, Some(handler)) {
        tracing::error!(%error, "a test command was registered twice");
    }
}

#[test]
fn install_key_bindings_when_keys_are_pressed_should_run_the_commands_in_their_context() {
    // Arrange
    let mut context = TestAppContext::single();
    let global_calls = Rc::new(Cell::new(0));
    let chord_calls = Rc::new(Cell::new(0));
    let inner_calls = Rc::new(Cell::new(0));
    let bound = context.update(|app| {
        register_counted(app, CommandId::new("test.global"), "Ctrl+Shift+O", None, &global_calls);
        register_counted(app, CommandId::new("test.chord"), "Ctrl+[, S", None, &chord_calls);
        register_counted(app, CommandId::new("test.inner"), "F2", Some("Inner"), &inner_calls);
        CommandDispatcher::register(app, Command::new(CommandId::new("test.unbindable"), "Unbindable").with_shortcut("Ctrl+Nothing"), None)?;
        Ok::<_, rustide_commands::CommandError>(install_key_bindings(app))
    });
    let (target, window) = context.add_window_view(|_, view_context| KeyTarget { inner_focus: view_context.focus_handle() });
    let inner_focus = window.update(|_, app| target.read(app).inner_focus.clone());

    // Act
    window.simulate_keystrokes("f2");
    let unfocused_inner = inner_calls.get();
    window.update(|window, app| window.focus(&inner_focus, app));
    window.simulate_keystrokes("ctrl-shift-o ctrl-[ s f2");

    // Assert
    assert_eq!(bound, Ok(3));
    assert_eq!(unfocused_inner, 0);
    assert_eq!((global_calls.get(), chord_calls.get(), inner_calls.get()), (1, 1, 1));
}

#[test]
fn install_key_bindings_when_two_contexts_hold_for_the_same_keys_should_run_the_command_of_the_narrower_one() {
    // Arrange
    let mut context = TestAppContext::single();
    let narrow_calls = Rc::new(Cell::new(0));
    let wide_calls = Rc::new(Cell::new(0));
    context.update(|app| {
        register_counted(app, CommandId::new("test.a-narrow"), "F3", Some("Inner && Narrow"), &narrow_calls);
        register_counted(app, CommandId::new("test.b-wide"), "F3", Some("Inner"), &wide_calls);
        install_key_bindings(app);
    });
    let (target, window) = context.add_window_view(|_, view_context| NarrowKeyTarget { inner_focus: view_context.focus_handle() });
    let inner_focus = window.update(|_, app| target.read(app).inner_focus.clone());
    window.update(|window, app| window.focus(&inner_focus, app));

    // Act
    window.simulate_keystrokes("f3");

    // Assert
    assert_eq!((narrow_calls.get(), wide_calls.get()), (1, 0), "the command bound in the narrower context wins, though bound by id first");
}

/// Covers UNDOREDO-009: each of a command's shortcuts runs it, in the same context as the first.
#[test]
fn install_key_bindings_when_a_command_has_more_shortcuts_should_run_it_for_each_in_its_context() {
    // Arrange
    let mut context = TestAppContext::single();
    let global_calls = Rc::new(Cell::new(0));
    let inner_calls = Rc::new(Cell::new(0));
    let bound = context.update(|app| {
        for (id, calls, shortcut_context) in [("test.global", &global_calls, None), ("test.inner", &inner_calls, Some("Inner"))] {
            let handler_calls = Rc::clone(calls);
            let handler: CommandHandler = Rc::new(move |_, _| {
                handler_calls.set(handler_calls.get() + 1);
                Ok(())
            });
            let command = Command::new(CommandId::new(id), "Counted");
            let command = match shortcut_context {
                Some(inner) => command.with_shortcut("F3").with_more_shortcuts(&["Ctrl+E, V"]).with_shortcut_context(inner),
                None => command.with_shortcut("Ctrl+Z").with_more_shortcuts(&["Alt+Backspace", "Shift+Alt+Backspace"]),
            };
            CommandDispatcher::register(app, command, Some(handler))?;
        }
        Ok::<_, rustide_commands::CommandError>(install_key_bindings(app))
    });
    let (target, window) = context.add_window_view(|_, view_context| KeyTarget { inner_focus: view_context.focus_handle() });
    let inner_focus = window.update(|_, app| target.read(app).inner_focus.clone());

    // Act
    window.simulate_keystrokes("f3 ctrl-e v");
    let outside_the_context = inner_calls.get();
    window.update(|window, app| window.focus(&inner_focus, app));
    window.simulate_keystrokes("f3 ctrl-e v ctrl-z alt-backspace shift-alt-backspace");

    // Assert
    assert_eq!(bound, Ok(5));
    assert_eq!(outside_the_context, 0);
    assert_eq!((global_calls.get(), inner_calls.get()), (3, 2));
}
