//! Unit tests for [`UndoService`], over the history of a text field.

use std::{cell::Cell, rc::Rc};

use gpui::{AppContext as _, Entity, TestAppContext, px, white};

use super::UndoService;
use crate::{DocumentWell, TextField, TextFieldStyle, UndoDirection, text_field_in_use::TextFieldInUse};

/// The service with a text field in use in which `count` characters were typed, and how often its observers were told something since.
fn service_with_steps(count: usize, context: &TestAppContext) -> (Entity<UndoService>, Entity<TextField>, Rc<Cell<usize>>) {
    let style = TextFieldStyle { caret: white(), caret_width: px(1.0), selection: white() };
    let notifications = Rc::new(Cell::new(0));
    let counter = Rc::clone(&notifications);
    let (service, field) = context.update(|app| {
        let documents = app.new(|_| DocumentWell::new());
        let service = UndoService::create(app, &documents);
        let field = app.new(|field_context| TextField::new("", style, field_context));
        TextFieldInUse::enter(app, field.downgrade());
        (service, field)
    });
    for _ in 0..count {
        context.update(|app| field.update(app, |typed, field_context| typed.type_text("a", field_context)));
    }
    context.update(|app| app.observe(&service, move |_, _| counter.set(counter.get() + 1)).detach());
    (service, field, notifications)
}

/// Covers UNDOREDO-013: the toolbar is drawn again when there comes to be something to undo, not for every key.
#[test]
fn observe_when_steps_are_added_should_notify_only_when_undo_or_redo_becomes_enabled_or_disabled() {
    // Arrange
    let context = TestAppContext::single();
    let (_service, field, notifications) = service_with_steps(0, &context);
    let mut seen = Vec::new();

    // Act
    for _ in 0..3 {
        context.update(|app| field.update(app, |typed, field_context| typed.type_text("a", field_context)));
        seen.push(notifications.get());
    }
    for _ in 0..3 {
        context.update(|app| UndoService::take_steps(UndoDirection::Undo, 1, None, app)).expect("there is a step");
        seen.push(notifications.get());
    }

    // Assert
    assert_eq!(seen, [1, 1, 1, 2, 2, 3], "undo becomes enabled, redo becomes enabled, undo becomes disabled");
}

/// Covers UNDOREDO-022 and UNDOREDO-024.
#[test]
fn select_when_a_list_is_open_should_select_at_least_one_row_and_at_most_all() {
    // Arrange
    let context = TestAppContext::single();
    let (service, _field, _notifications) = service_with_steps(3, &context);
    context.update(|app| service.update(app, |opened, service_context| opened.open_list(UndoDirection::Undo, service_context))).expect("there are steps");

    for (count, expected, line) in [(2, 2, "Undo 2 Actions"), (0, 1, "Undo 1 Action"), (3, 3, "Undo 3 Actions"), (usize::MAX, 3, "Undo 3 Actions")] {
        // Act
        context.update(|app| service.update(app, |selected, service_context| selected.select(count, service_context)));

        // Assert
        let shown = context.read(|app| (service.read(app).selected_count(UndoDirection::Undo), service.read(app).count_line(UndoDirection::Undo)));
        assert_eq!(shown, (expected, Some(line.to_owned())), "case: {count}");
    }
}

#[test]
fn select_when_no_list_is_open_should_do_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let (service, _field, notifications) = service_with_steps(3, &context);

    // Act
    context.update(|app| {
        service.update(app, |selected, service_context| {
            selected.select(2, service_context);
            selected.close_list(UndoDirection::Undo, service_context);
        });
    });

    // Assert
    assert_eq!(context.read(|app| service.read(app).selected_count(UndoDirection::Undo)), 0);
    assert_eq!(notifications.get(), 0);
}

/// Covers UNDOREDO-020 and UNDOREDO-028: one list at a time, and none once its steps have changed or with nothing to show.
#[test]
fn open_list_when_the_steps_change_or_the_other_list_opens_should_close_the_list() {
    // Arrange
    let context = TestAppContext::single();
    let (service, field, _notifications) = service_with_steps(3, &context);
    let open = |direction| context.update(|app| service.update(app, |opened, service_context| opened.open_list(direction, service_context)));
    let open_lists = || context.read(|app| [UndoDirection::Undo, UndoDirection::Redo].map(|direction| service.read(app).is_list_open(direction)));

    // Act
    let empty = open(UndoDirection::Redo);
    context.update(|app| UndoService::take_steps(UndoDirection::Undo, 1, None, app)).expect("there is a step");
    let undo_list = (open(UndoDirection::Undo), open_lists());
    let redo_list = (open(UndoDirection::Redo), open_lists());
    context.update(|app| field.update(app, |typed, field_context| typed.type_text("a", field_context)));

    // Assert
    assert_eq!(empty, Err("There is nothing to redo.".to_owned()));
    assert_eq!((undo_list, redo_list), ((Ok(()), [true, false]), (Ok(()), [false, true])));
    assert_eq!(open_lists(), [false, false]);
}

/// Covers UNDOREDO-062.
#[test]
fn take_steps_when_there_are_fewer_should_say_how_many_there_are() {
    for (count, expected) in [(0, "There is nothing to undo."), (1, "There is only 1 step to undo."), (4, "There are only 4 steps to undo.")] {
        // Arrange
        let context = TestAppContext::single();
        let (_service, _field, _notifications) = service_with_steps(count, &context);

        // Act
        let refusal = context.update(|app| UndoService::take_steps(UndoDirection::Undo, 5, None, app));

        // Assert
        assert_eq!(refusal, Err(expected.to_owned()), "case: {count} steps");
    }
}
