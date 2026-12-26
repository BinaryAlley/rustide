//! Unit tests for [`ToolWindowHistory`], over the undo service that reads it.

use std::cell::Cell;

use gpui::{AppContext as _, TestAppContext};

use super::*;
use crate::{DocumentWell, EditTarget, HistoryStep, undo_service::UndoService};

/// The tool window with a history.
const TYPED_IN: ToolWindowId = ToolWindowId::new("typed-in");

/// A tool window without one.
const PLAIN: ToolWindowId = ToolWindowId::new("plain");

/// What has a text that is typed in a tool window.
#[derive(Default)]
struct TypedLine {
    /// The text.
    text: String,
    /// Its history.
    history: TextHistory,
}

impl TypedLine {
    /// Returns the history.
    const fn history(&self) -> &TextHistory {
        &self.history
    }

    /// Puts `text` behind the text.
    fn type_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        let end = self.text.len();
        self.history.record(HistoryStep { name: "Typing", start: end, removed: String::new(), inserted: text.to_owned(), anchor: end, head: end });
        self.text.push_str(text);
        context.notify();
    }

    /// Takes `count` steps in `direction`.
    fn take_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) {
        for _ in 0..count {
            let Some(taken) = self.history.take(direction) else { break };
            self.text.replace_range(taken.replaced, taken.inserted);
        }
        context.notify();
    }
}

/// Registers the history of a new line for [`TYPED_IN`] and lets the user work there. Returns the line, and how often the observers of the undo service were
/// told something since.
fn typed_in(context: &TestAppContext) -> (Entity<TypedLine>, Rc<Cell<usize>>) {
    let notifications = Rc::new(Cell::new(0));
    let counter = Rc::clone(&notifications);
    let line = context.update(|app| {
        let documents = app.new(|_| DocumentWell::new());
        let service = UndoService::create(app, &documents);
        app.observe(&service, move |_, _| counter.set(counter.get() + 1)).detach();
        let line = app.new(|_| TypedLine::default());
        ToolWindowHistory::add_tool_window(app, TYPED_IN, ToolWindowHistory::new(&line, TypedLine::history, TypedLine::take_steps));
        ToolWindowInUse::enter(app, TYPED_IN);
        line
    });
    (line, notifications)
}

/// Covers UNDOREDO-010 and UNDOREDO-013: Undo and Redo act on the history of the tool window that the user works in, and the buttons follow it. They do not
/// once the user works in a tool window without one.
#[test]
fn in_use_when_the_tool_window_has_a_history_should_be_what_undo_acts_on() {
    // Arrange
    let context = TestAppContext::single();
    let (line, notifications) = typed_in(&context);
    let count = |direction| context.read(|app| UndoService::step_count(direction, app));
    let mut seen = Vec::new();

    // Act
    for text in ["a", "b"] {
        context.update(|app| line.update(app, |typed, line_context| typed.type_text(text, line_context)));
        seen.push((count(UndoDirection::Undo), count(UndoDirection::Redo), notifications.get()));
    }
    let taken = context.update(|app| UndoService::take_steps(UndoDirection::Undo, 2, None, app));
    seen.push((count(UndoDirection::Undo), count(UndoDirection::Redo), notifications.get()));
    let again = context.update(|app| UndoService::take_steps(UndoDirection::Redo, 1, None, app));
    let text = context.read(|app| line.read(app).text.clone());
    context.update(|app| ToolWindowInUse::enter(app, PLAIN));
    let elsewhere = (count(UndoDirection::Undo), notifications.get());

    // Assert
    assert_eq!(seen, [(1, 0, 1), (2, 0, 1), (0, 2, 2)], "observers are told when something becomes enabled or disabled");
    assert_eq!((taken, again, text.as_str()), (Ok(None), Ok(None), "a"));
    assert_eq!(elsewhere, (0, 4));
}

/// Covers UNDOREDO-063: the history is the user's. An agent is refused before and after something was typed, with the same words, and Undo counts as enabled
/// for it either way.
#[test]
fn check_steps_when_an_agent_asks_should_refuse_whatever_steps_there_are() {
    // Arrange
    let context = TestAppContext::single();
    let (line, _notifications) = typed_in(&context);
    let ask = || {
        context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
                (UndoService::take_steps(UndoDirection::Undo, 1, None, agent_app).err(), UndoService::can_take(UndoDirection::Undo, agent_app))
            })
        })
    };

    // Act
    let of_empty = ask();
    context.update(|app| line.update(app, |typed, line_context| typed.type_text("wombat", line_context)));
    let of_typed = ask();

    // Assert
    assert_eq!(of_empty, of_typed);
    assert!(of_typed.0.is_some_and(|words| words.contains("Only the user")));
    assert_eq!((of_typed.1, context.read(|app| line.read(app).text.clone())), (true, "wombat".to_owned()));
}

/// Covers UNDOREDO-028: an open list shows the steps of one history, so those of another tool window are not the same, and neither is anything else.
#[test]
fn is_same_when_the_owner_is_another_one_should_return_false() {
    // Arrange
    let context = TestAppContext::single();
    let [first, second] = context.update(|app| {
        [(); 2].map(|()| {
            let line = app.new(|_| TypedLine::default());
            EditTarget::ToolWindowHistory(ToolWindowHistory::new(&line, TypedLine::history, TypedLine::take_steps))
        })
    });

    // Act
    let answers = (first.is_same(&first.clone()), first.is_same(&second));

    // Assert
    assert_eq!(answers, (true, false));
    assert!(!format!("{first:?}").contains("TypedLine"));
}
