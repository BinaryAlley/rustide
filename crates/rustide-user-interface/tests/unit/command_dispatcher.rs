//! Unit tests for [`CommandDispatcher`].

use std::{cell::Cell, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome};

use crate::{CommandDispatcher, CommandHandler, StatusMessage, command_dispatcher::not_available_message};

#[test]
fn not_available_message_when_label_ends_with_dots_should_leave_them_out() {
    // Act
    let message = not_available_message("Batch Build...");

    // Assert
    assert_eq!(message, "Batch Build is not available in Rustide yet.");
}

#[test]
fn run_when_command_is_available_should_call_its_handler() {
    // Arrange
    let mut context = TestAppContext::single();
    let calls = Rc::new(Cell::new(0));
    let handler_calls = Rc::clone(&calls);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_calls.set(handler_calls.get() + 1);
        Ok(())
    });
    let id = CommandId::new("test.available");
    context.update(|app| CommandDispatcher::register(app, Command::new(id, "Available"), Some(handler))).expect("the id is new");
    let window = context.add_empty_window();

    // Act
    window.update(|_, app| CommandDispatcher::run(id, &CommandArguments::default(), app));

    // Assert
    assert_eq!(calls.get(), 1);
}

#[test]
fn run_when_command_does_nothing_yet_should_say_so_in_the_status_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let calls = Rc::new(Cell::new(0));
    let handler_calls = Rc::clone(&calls);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_calls.set(handler_calls.get() + 1);
        Ok(())
    });
    let not_implemented = CommandId::new("test.not-implemented");
    let without_handler = CommandId::new("test.without-handler");
    context.update(|app| {
        CommandDispatcher::register(app, Command::new(not_implemented, "Print...").not_implemented(), Some(handler)).expect("the id is new");
        CommandDispatcher::register(app, Command::new(without_handler, "Clone"), None).expect("the id is new");
    });
    let window = context.add_empty_window();

    // Act
    let messages = window.update(|_, app| {
        CommandDispatcher::run(not_implemented, &CommandArguments::default(), app);
        let first = StatusMessage::text(app);
        CommandDispatcher::run(without_handler, &CommandArguments::default(), app);
        (first, StatusMessage::text(app))
    });

    // Assert
    assert_eq!(calls.get(), 0);
    assert_eq!(messages.0.as_ref(), "Print is not available in Rustide yet.");
    assert_eq!(messages.1.as_ref(), "Clone is not available in Rustide yet.");
}

#[test]
fn run_when_command_is_unknown_should_change_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let window = context.add_empty_window();

    // Act
    let message = window.update(|_, app| {
        CommandDispatcher::run(CommandId::new("test.unknown"), &CommandArguments::default(), app);
        StatusMessage::text(app)
    });

    // Assert
    assert_eq!(message.as_ref(), StatusMessage::READY);
}

#[test]
fn register_when_id_is_taken_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    let id = CommandId::new("test.duplicate");
    context.update(|app| CommandDispatcher::register(app, Command::new(id, "First"), None)).expect("the id is new");

    // Act
    let result = context.update(|app| CommandDispatcher::register(app, Command::new(id, "Second"), None));

    // Assert
    assert_eq!(result, Err(CommandError::DuplicateId { id }));
    assert_eq!(context.read(|app| CommandDispatcher::command(app, id)).map(|command| command.label), Some("First"));
}

/// The parameters of the test command that needs a node.
const NODE_PARAMETERS: &[rustide_commands::CommandParameter] =
    &[rustide_commands::CommandParameter { name: "node", description: "The node.", kind: rustide_commands::ParameterKind::Text, is_required: true }];

#[test]
fn run_when_command_completes_or_fails_should_return_that_outcome() {
    // Arrange
    let context = TestAppContext::single();
    let handler: CommandHandler = Rc::new(|arguments, _| match arguments.get("node") {
        Some("good") => Ok(()),
        Some(_) | None => Err("that node cannot be used".to_owned()),
    });
    let id = CommandId::new("test.with-node");
    context
        .update(|app| CommandDispatcher::register(app, Command::new(id, "With Node").with_parameters(NODE_PARAMETERS), Some(handler)))
        .expect("the id is new");

    // Act
    let completed = context.update(|app| CommandDispatcher::run(id, &CommandArguments::default().with("node", "good"), app));
    let failed = context.update(|app| CommandDispatcher::run(id, &CommandArguments::default().with("node", "bad"), app));
    let failed_message = context.read(StatusMessage::text);
    let missing = context.update(|app| CommandDispatcher::run(id, &CommandArguments::default(), app));
    let unknown = context.update(|app| CommandDispatcher::run(CommandId::new("test.unknown"), &CommandArguments::default(), app));

    // Assert
    assert_eq!(completed, CommandOutcome::Completed);
    assert_eq!(failed, CommandOutcome::Failed { message: "that node cannot be used".to_owned() });
    assert_eq!(failed_message.as_ref(), "that node cannot be used");
    assert!(matches!(missing, CommandOutcome::Failed { message } if message.contains("node")));
    assert_eq!(unknown, CommandOutcome::Unknown);
}

#[test]
fn commands_when_several_are_registered_should_return_them_sorted() {
    // Arrange
    let context = TestAppContext::single();
    context
        .update(|app| {
            CommandDispatcher::register(app, Command::new(CommandId::new("test.b"), "B"), None)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.a"), "A"), None)
        })
        .expect("the ids are new");

    // Act
    let ids: Vec<CommandId> = context.read(CommandDispatcher::commands).into_iter().map(|command| command.id).collect();

    // Assert
    assert_eq!(ids, [CommandId::new("test.a"), CommandId::new("test.b")]);
}
