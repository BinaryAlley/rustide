//! Unit tests for [`UndoService`], over the history of a text field.

use std::{cell::Cell, rc::Rc};

use gpui::{App, AppContext as _, Entity, TestAppContext, px, white};
use rustide_commands::{CommandOrigin, ReadingNeeds};

use super::UndoService;
use crate::{CommandDispatcher, DocumentWell, READ_PROGRAM_OUTPUT, StatePart, TextField, TextFieldStyle, UndoDirection, text_field_in_use::TextFieldInUse};

/// The service with a text field in use in which something was typed `count` times, several characters at once so that each time is
/// a step of its own (UNDOREDO-012), and how often its observers were told something since.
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
        context.update(|app| field.update(app, |typed, field_context| typed.type_text("ab", field_context)));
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
        context.update(|app| field.update(app, |typed, field_context| typed.type_text("ab", field_context)));
        seen.push(notifications.get());
    }
    for _ in 0..3 {
        context.update(|app| UndoService::take_steps(UndoDirection::Undo, 1, None, app)).expect("there is a step");
        seen.push(notifications.get());
    }

    // Assert
    assert_eq!(seen, [1, 1, 1, 2, 2, 3], "undo becomes enabled, redo becomes enabled, undo becomes disabled");
}

/// Covers UNDOREDO-010: a text field that is gone, as when its dialog closes, is no longer what Undo acts on, and Undo becomes disabled.
#[test]
fn refresh_when_the_text_field_in_use_is_gone_should_let_go_of_its_steps() {
    // Arrange
    let context = TestAppContext::single();
    let (_service, field, notifications) = service_with_steps(2, &context);

    // Act
    context.update(|_| drop(field));

    // Assert
    let has_field = context.read(|app| TextFieldInUse::current(app).is_some());
    let undone = context.update(|app| UndoService::take_steps(UndoDirection::Undo, 1, None, app));
    assert_eq!((has_field, notifications.get()), (false, 1));
    assert_eq!(undone, Err("There is nothing to undo.".to_owned()));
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
    context.update(|app| field.update(app, |typed, field_context| typed.type_text("ab", field_context)));

    // Assert
    assert_eq!(empty, Err("There is nothing to redo.".to_owned()));
    assert_eq!((undo_list, redo_list), ((Ok(()), [true, false]), (Ok(()), [false, true])));
    assert_eq!(open_lists(), [false, false]);
}

/// Covers UNDOREDO-010 and UNDOREDO-013: a text field that is gone, such as that of the box for a new name, is not in use any more, and the toolbar is drawn
/// again without its steps.
#[test]
fn observe_when_the_field_in_use_is_gone_should_leave_nothing_to_undo_in_it() {
    // Arrange
    let context = TestAppContext::single();
    let (_service, field, notifications) = service_with_steps(1, &context);

    // Act
    context.update(|_| drop(field));

    // Assert
    let is_in_use = context.read(|app| TextFieldInUse::current(app).is_some());
    let can_undo = context.read(|app| UndoService::can_take(UndoDirection::Undo, app));
    assert_eq!((is_in_use, can_undo, notifications.get()), (false, false, 1));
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

/// Covers DEBUGRUN-082 (Copying): how often a person changed a text that is kept from agents, and how, is told to no agent, neither by the state nor by what
/// its commands answer. The person sees all of it.
#[test]
fn to_json_when_the_field_is_kept_from_agents_should_not_tell_its_steps() {
    // Arrange
    let shown = [0, 3].map(|count| {
        let context = TestAppContext::single();
        let (service, field, _notifications) = service_with_steps(count, &context);
        context.update(|app| field.update(app, |kept, _| kept.set_reading_needs(&ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT)))));
        let read = |app: &mut App| {
            let state = service.read(app).to_json(UndoDirection::Undo, StatePart::default(), app);
            let refusals = [1, 9].map(|steps| UndoService::take_steps(UndoDirection::Undo, steps, None, app).err());
            let opened = service.update(app, |asked, service_context| asked.open_list(UndoDirection::Undo, service_context)).err();
            (state, refusals, opened, UndoService::can_take(UndoDirection::Undo, app))
        };

        // Act
        let of_agent = context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), read));
        let of_person = context.read(|app| service.read(app).to_json(UndoDirection::Undo, StatePart::default(), app));
        (of_agent, of_person)
    });

    // Assert
    let [(of_none, _), (of_three, of_person)] = shown;
    assert_eq!(of_none, of_three);
    assert!(of_three.0["withheld"].as_str().is_some_and(|words| words.contains(READ_PROGRAM_OUTPUT.name)), "{}", of_three.0);
    assert!(of_three.2.is_some_and(|words| words.contains(READ_PROGRAM_OUTPUT.name)));
    assert_eq!(of_person["stepCount"], 3);
}
