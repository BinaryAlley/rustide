//! Unit tests for binding command shortcuts to keys.

use std::{cell::Cell, rc::Rc};

use gpui::{Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div};
use rustide_commands::{Command, CommandArguments, CommandId};

use crate::{CommandDispatcher, CommandHandler, ListUsedLast, RunCommandAction, install_key_bindings, key_bindings::run_shortcut};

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

/// Covers IMMEDIATE-036: a command works in its further context too, before one that has the same keys in the view there, and nowhere else.
#[test]
fn install_key_bindings_when_a_command_has_a_further_context_should_run_it_there_before_those_of_the_view() {
    // Arrange
    let mut context = TestAppContext::single();
    let list_calls = Rc::new(Cell::new(0));
    let view_calls = Rc::new(Cell::new(0));
    let handler_calls = Rc::clone(&list_calls);
    let bound = context.update(|app| {
        let handler: CommandHandler = Rc::new(move |_, _| {
            handler_calls.set(handler_calls.get() + 1);
            Ok(())
        });
        let command = Command::new(CommandId::new("test.a-list"), "Counted").with_shortcut("F3").with_shortcut_context("Editor && List");
        CommandDispatcher::register(app, command.with_further_context("Narrow"), Some(handler)).expect("the id is new");
        register_counted(app, CommandId::new("test.b-view"), "F3", Some("Inner"), &view_calls);
        install_key_bindings(app)
    });
    let (target, window) = context.add_window_view(|_, view_context| NarrowKeyTarget { inner_focus: view_context.focus_handle() });
    let inner_focus = window.update(|_, app| target.read(app).inner_focus.clone());

    // Act
    window.simulate_keystrokes("f3");
    let outside = (list_calls.get(), view_calls.get());
    window.update(|window, app| window.focus(&inner_focus, app));
    window.simulate_keystrokes("f3");

    // Assert
    assert_eq!((bound, outside), (3, (0, 0)));
    assert_eq!((list_calls.get(), view_calls.get()), (1, 0));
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

/// A window with an element deep in a view with the `Owner` key context and one outside of it. It counts the keys that no command took.
struct OwnerWindow {
    /// The focus of the element in the view.
    owned_focus: FocusHandle,
    /// The focus of the element outside.
    other_focus: FocusHandle,
    /// How many keys reached the window.
    key_count: Rc<Cell<u32>>,
}

impl Render for OwnerWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let key_count = Rc::clone(&self.key_count);
        let inner = div().key_context("Inner").child(div().track_focus(&self.owned_focus).size_full());
        div()
            .size_full()
            .on_action(run_shortcut)
            .on_key_down(move |_, _, _| key_count.set(key_count.get() + 1))
            .child(div().key_context("Owner").child(inner))
            .child(div().track_focus(&self.other_focus).size_full())
    }
}

/// Covers FINDFILES-021: of several commands with the same keys the one runs whose views hold the focus, and elsewhere another one, unless it is disabled. When
/// all are, the key goes on.
#[test]
fn run_shortcut_when_commands_share_keys_should_run_the_one_for_the_focus_that_is_enabled() {
    let cases = [
        ("in the views", true, [true, true], [1, 0, 0]),
        ("in the views, disabled", true, [false, true], [0, 1, 0]),
        ("elsewhere", false, [true, true], [0, 1, 0]),
        ("elsewhere, the other one disabled", false, [true, false], [1, 0, 0]),
        ("all disabled", true, [false, false], [0, 0, 1]),
    ];
    for (case, is_owned, enabled, expected) in cases {
        for is_owner_first in [true, false] {
            // Arrange
            let mut context = TestAppContext::single();
            let calls = [Rc::new(Cell::new(0)), Rc::new(Cell::new(0))];
            let ids = if is_owner_first { ["test.a", "test.b"] } else { ["test.b", "test.a"] }.map(CommandId::new);
            context.update(|app| {
                for (index, id) in ids.into_iter().enumerate() {
                    let handler_calls = Rc::clone(&calls[index]);
                    let handler: CommandHandler = Rc::new(move |_, _| {
                        handler_calls.set(handler_calls.get() + 1);
                        Ok(())
                    });
                    let command = Command::new(id, "Counted").with_shortcut("F4");
                    let command = if index == 0 { command.with_preferred_context("Owner") } else { command };
                    CommandDispatcher::register(app, command, Some(handler)).expect("the id is new");
                    CommandDispatcher::set_enablement(app, id, Rc::new(move |_| enabled[index]));
                }
                install_key_bindings(app);
            });
            let key_count = Rc::new(Cell::new(0));
            let counted = Rc::clone(&key_count);
            let (owner, window) = context.add_window_view(|_, view_context| OwnerWindow {
                owned_focus: view_context.focus_handle(),
                other_focus: view_context.focus_handle(),
                key_count: counted,
            });
            window.update(|drawn, app| {
                let handle = if is_owned { owner.read(app).owned_focus.clone() } else { owner.read(app).other_focus.clone() };
                drawn.focus(&handle, app);
            });

            // Act
            window.simulate_keystrokes("f4");

            // Assert
            assert_eq!([calls[0].get(), calls[1].get(), key_count.get()], expected, "{case}, registered first: {is_owner_first}");
        }
    }
}

/// Covers FINDREF-015: a shortcut that the commands of two lists have runs the one whose list was used last, whichever was registered first.
#[test]
fn run_shortcut_when_lists_share_keys_should_run_the_command_of_the_list_used_last() {
    // Arrange
    let mut context = TestAppContext::single();
    let calls = [Rc::new(Cell::new(0)), Rc::new(Cell::new(0))];
    let lists = [("first", CommandId::new("test.a")), ("second", CommandId::new("test.b"))];
    context.update(|app| {
        for ((list, id), count) in lists.into_iter().zip(&calls) {
            let handler_calls = Rc::clone(count);
            let handler: CommandHandler = Rc::new(move |_, _| {
                handler_calls.set(handler_calls.get() + 1);
                Ok(())
            });
            CommandDispatcher::register(app, Command::new(id, "Counted").with_shortcut("F4"), Some(handler)).expect("the id is new");
            ListUsedLast::share_keys(app, list, [id]);
        }
        install_key_bindings(app);
    });
    let (owner, window) = context.add_window_view(|_, view_context| OwnerWindow {
        owned_focus: view_context.focus_handle(),
        other_focus: view_context.focus_handle(),
        key_count: Rc::default(),
    });
    window.update(|drawn, app| {
        let handle = owner.read(app).other_focus.clone();
        drawn.focus(&handle, app);
    });
    let mut counts = Vec::new();

    for list in ["first", "second", "first"] {
        // Act
        window.update(|_, app| ListUsedLast::use_list(app, list));
        window.simulate_keystrokes("f4");
        counts.push((calls[0].get(), calls[1].get()));
    }

    // Assert
    assert_eq!(counts, [(1, 0), (1, 1), (2, 1)]);
}
