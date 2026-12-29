//! Unit tests for [`CommandDispatcher`].

use std::{
    cell::{Cell, RefCell},
    env,
    fmt::{self, Write as _},
    path::Path,
    rc::Rc,
    sync::Arc,
};

use gpui::{App, TestAppContext};
use parking_lot::Mutex;
use rustide_commands::{
    AgentAccess, AgentConnectionId, AgentPermission, Command, CommandArguments, CommandAvailability, CommandError, CommandId, CommandOrigin, CommandOutcome,
    CommandParameter, Guarded, MenuItem, ParameterKind, PermissionNeed,
};
use tracing::{
    Event, Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
    subscriber::with_default,
};

use crate::{
    CommandDispatcher, CommandHandler, READ_PROGRAM_OUTPUT, StatusMessage, TextByReader, ToolWindowId,
    command_dispatcher::{not_available_message, not_enabled_message, permission_refusal},
};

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
const NODE_PARAMETERS: &[CommandParameter] = &[CommandParameter { name: "node", description: "The node.", kind: ParameterKind::Text, is_required: true }];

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

/// Covers NOTDONE-001, NOTDONE-003 and NOTDONE-005.
#[test]
fn is_implemented_when_commands_differ_should_be_true_only_for_an_available_command_with_a_handler() {
    // Arrange
    let context = TestAppContext::single();
    let available = CommandId::new("test.available");
    let without_handler = CommandId::new("test.without-handler");
    let not_implemented = CommandId::new("test.not-implemented");
    let handler: CommandHandler = Rc::new(|_, _| Ok(()));
    context
        .update(|app| {
            CommandDispatcher::register(app, Command::new(available, "Available"), Some(Rc::clone(&handler)))?;
            CommandDispatcher::register(app, Command::new(without_handler, "Clone"), None)?;
            CommandDispatcher::register(app, Command::new(not_implemented, "Print...").not_implemented(), Some(handler))
        })
        .expect("the ids are new");
    let cases = [
        ("an available command with a handler", available, true),
        ("an available command with no handler does nothing when run", without_handler, false),
        ("a command registered as not implemented, even with a handler", not_implemented, false),
        ("a command that is not registered at all", CommandId::new("test.unregistered"), false),
    ];

    for (case, id, expected) in cases {
        // Act
        let is_implemented = context.read(|app| CommandDispatcher::is_implemented(app, id));

        // Assert
        assert_eq!(is_implemented, expected, "case: {case}");
    }
}

/// Covers NOTDONE-005.
#[test]
fn is_implemented_when_no_command_was_ever_registered_should_return_false() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let is_implemented = context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("test.anything")));

    // Assert
    assert!(!is_implemented);
}

/// Covers NOTDONE-005.
#[test]
fn is_implemented_when_an_unregistered_command_is_then_registered_as_available_with_a_handler_should_turn_true() {
    // Arrange
    let context = TestAppContext::single();
    let id = CommandId::new("test.build-solution");
    let before = context.read(|app| CommandDispatcher::is_implemented(app, id));
    let handler: CommandHandler = Rc::new(|_, _| Ok(()));
    context.update(|app| CommandDispatcher::register(app, Command::new(id, "Build Solution"), Some(handler))).expect("the id is new");

    // Act
    let after = context.read(|app| CommandDispatcher::is_implemented(app, id));

    // Assert
    assert!(!before, "a command that is not registered counts as not implemented");
    assert!(after, "registering it as available with its handler removes the mark");
}

/// Covers NOTDONE-001, NOTDONE-002 and NOTDONE-005.
#[test]
fn is_menu_item_implemented_when_rows_differ_should_follow_whether_their_commands_do_something() {
    // Arrange
    let context = TestAppContext::single();
    let available = CommandId::new("test.available");
    let without_handler = CommandId::new("test.without-handler");
    let not_implemented = CommandId::new("test.not-implemented");
    let handler: CommandHandler = Rc::new(|_, _| Ok(()));
    context
        .update(|app| {
            CommandDispatcher::register(app, Command::new(available, "Available"), Some(Rc::clone(&handler)))?;
            CommandDispatcher::register(app, Command::new(without_handler, "Clone"), None)?;
            CommandDispatcher::register(app, Command::new(not_implemented, "Print...").not_implemented(), Some(handler))
        })
        .expect("the ids are new");
    let cases = [
        ("an implemented command row", MenuItem::Command(available), true),
        ("a not-implemented command row", MenuItem::Command(not_implemented), false),
        ("a dimmed row of an implemented command", MenuItem::DisabledCommand(available), true),
        ("a dimmed row of a not-implemented command", MenuItem::DisabledCommand(not_implemented), false),
        ("a row of an available command with no handler", MenuItem::Command(without_handler), false),
        ("a dimmed row of an available command with no handler", MenuItem::DisabledCommand(without_handler), false),
        ("a row of a command that is not registered", MenuItem::Command(CommandId::new("test.unregistered")), false),
        (
            "a submenu whose command rows are all not implemented",
            MenuItem::Submenu {
                label: "Outer",
                items: vec![MenuItem::Command(not_implemented), MenuItem::Submenu { label: "Inner", items: vec![MenuItem::DisabledCommand(without_handler)] }],
            },
            false,
        ),
        (
            "a submenu with one implemented command row inside a nested submenu",
            MenuItem::Submenu {
                label: "Outer",
                items: vec![MenuItem::Command(not_implemented), MenuItem::Submenu { label: "Inner", items: vec![MenuItem::Command(available)] }],
            },
            true,
        ),
        ("a submenu with no command rows", MenuItem::Submenu { label: "Add", items: vec![MenuItem::Separator] }, false),
    ];

    for (case, item, expected) in cases {
        // Act
        let is_implemented = context.read(|app| CommandDispatcher::is_menu_item_implemented(app, &item));

        // Assert
        assert_eq!(is_implemented, expected, "case: {case}");
    }
}

/// Covers NOTDONE-002: a menu title of the menu strip is marked by the rows of its whole menu.
#[test]
fn is_menu_implemented_when_menus_differ_should_be_true_exactly_when_a_command_row_inside_is_implemented() {
    // Arrange
    let context = TestAppContext::single();
    let available = CommandId::new("test.available");
    let without_handler = CommandId::new("test.without-handler");
    let not_implemented = CommandId::new("test.not-implemented");
    let handler: CommandHandler = Rc::new(|_, _| Ok(()));
    context
        .update(|app| {
            CommandDispatcher::register(app, Command::new(available, "Available"), Some(handler))?;
            CommandDispatcher::register(app, Command::new(without_handler, "Clone"), None)?;
            CommandDispatcher::register(app, Command::new(not_implemented, "Print...").not_implemented(), None)
        })
        .expect("the ids are new");
    let cases = [
        ("a menu with no rows", Vec::new(), false),
        ("a menu of separators and empty submenus", vec![MenuItem::Separator, MenuItem::Submenu { label: "New", items: Vec::new() }], false),
        (
            "a menu whose command rows all do nothing",
            vec![
                MenuItem::Command(not_implemented),
                MenuItem::Separator,
                MenuItem::DisabledCommand(without_handler),
                MenuItem::Command(CommandId::new("test.unregistered")),
            ],
            false,
        ),
        (
            "a menu with one implemented row inside a nested submenu",
            vec![
                MenuItem::Command(not_implemented),
                MenuItem::Submenu { label: "Open", items: vec![MenuItem::Submenu { label: "Deeper", items: vec![MenuItem::Command(available)] }] },
            ],
            true,
        ),
        ("a menu with a dimmed row of an implemented command", vec![MenuItem::DisabledCommand(available)], true),
    ];

    for (case, items, expected) in cases {
        // Act
        let is_implemented = context.read(|app| CommandDispatcher::is_menu_implemented(app, &items));

        // Assert
        assert_eq!(is_implemented, expected, "case: {case}");
    }
}

#[test]
fn not_enabled_message_when_label_ends_with_dots_should_leave_them_out() {
    // Act
    let message = not_enabled_message("Navigate Backward...");

    // Assert
    assert_eq!(message, "Navigate Backward is disabled right now.");
}

#[test]
fn is_enabled_when_the_command_has_no_enablement_or_one_that_says_so_should_follow_it() {
    // Arrange
    let context = TestAppContext::single();
    let plain = CommandId::new("test.plain");
    let switched = CommandId::new("test.switched");
    let is_on = Rc::new(Cell::new(false));
    let enablement_on = Rc::clone(&is_on);
    context.update(|app| CommandDispatcher::set_enablement(app, switched, Rc::new(move |_| enablement_on.get())));

    // Act
    let before = context.read(|app| (CommandDispatcher::is_enabled(app, plain), CommandDispatcher::is_enabled(app, switched)));
    is_on.set(true);
    let after = context.read(|app| CommandDispatcher::is_enabled(app, switched));

    // Assert
    assert_eq!(before, (true, false));
    assert!(after);
}

/// Covers FINDFILES-073: one command can be enabled in one tool window and disabled in another, and without a window the answer is where it acts now.
#[test]
fn is_enabled_in_when_the_enablement_is_by_tool_window_should_answer_for_the_given_one() {
    // Arrange
    let context = TestAppContext::single();
    let [by_window, plain, without_any] = ["test.by-window", "test.plain", "test.without-any"].map(CommandId::new);
    let [first, second] = ["first", "second"].map(ToolWindowId::new);
    context.update(|app| {
        CommandDispatcher::set_tool_window_enablement(app, by_window, Rc::new(move |tool_window, _| tool_window.unwrap_or(second) == first));
        CommandDispatcher::set_enablement(app, plain, Rc::new(|_| false));
    });

    // Act
    let answers = context.read(|app| {
        [by_window, plain, without_any].map(|id| [Some(first), Some(second), None].map(|window| CommandDispatcher::is_enabled_in(app, id, window)))
    });

    // Assert
    assert_eq!(answers, [[true, false, false], [false; 3], [true; 3]]);
    assert!(!context.read(|app| CommandDispatcher::is_enabled(app, by_window)));
}

#[test]
fn is_visible_when_the_command_has_no_visibility_or_one_that_says_so_should_follow_it() {
    // Arrange
    let context = TestAppContext::single();
    let plain = CommandId::new("test.plain");
    let switched = CommandId::new("test.switched");
    let is_on = Rc::new(Cell::new(false));
    let visibility_on = Rc::clone(&is_on);
    let without_any = context.read(|app| CommandDispatcher::is_visible(app, switched));
    context.update(|app| CommandDispatcher::set_visibility(app, switched, Rc::new(move |_| visibility_on.get())));

    // Act
    let before = context.read(|app| (CommandDispatcher::is_visible(app, plain), CommandDispatcher::is_visible(app, switched)));
    is_on.set(true);
    let after = context.read(|app| CommandDispatcher::is_visible(app, switched));

    // Assert
    assert_eq!((without_any, before, after), (true, (true, false), true));
}

/// Covers NAVHIST-033: a disabled command does nothing and shows no message; only its outcome says it did not run.
#[test]
fn run_when_the_command_is_disabled_should_fail_without_calling_its_handler_or_showing_a_message() {
    // Arrange
    let mut context = TestAppContext::single();
    let calls = Rc::new(Cell::new(0));
    let handler_calls = Rc::clone(&calls);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_calls.set(handler_calls.get() + 1);
        Ok(())
    });
    let id = CommandId::new("test.disabled");
    context.update(|app| {
        StatusMessage::set(app, StatusMessage::READY);
        CommandDispatcher::register(app, Command::new(id, "Navigate Backward").with_shortcut("Ctrl+-"), Some(handler)).expect("the id is new");
        CommandDispatcher::set_enablement(app, id, Rc::new(|_| false));
    });
    let window = context.add_empty_window();

    // Act
    let outcome = window.update(|_, app| CommandDispatcher::run(id, &CommandArguments::default(), app));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "automation is told it did not run: {outcome:?}");
    assert_eq!(calls.get(), 0);
    assert_eq!(context.read(StatusMessage::text).as_ref(), StatusMessage::READY, "no message anywhere, not in the status bar either");
}

/// Covers SETOOL-020: a command that has nothing to do is enabled, fails with the reason and shows no message. It runs again as soon as there is something to
/// do.
#[test]
fn run_when_the_run_check_says_no_should_fail_silently_with_its_reason_and_stay_enabled() {
    // Arrange
    let context = TestAppContext::single();
    let calls = Rc::new(Cell::new(0));
    let handler_calls = Rc::clone(&calls);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_calls.set(handler_calls.get() + 1);
        Ok(())
    });
    let id = CommandId::new("test.home");
    let has_work = Rc::new(Cell::new(false));
    let checked_work = Rc::clone(&has_work);
    context.update(|app| {
        StatusMessage::set(app, StatusMessage::READY);
        CommandDispatcher::register(app, Command::new(id, "Home"), Some(handler)).expect("the id is new");
        CommandDispatcher::set_run_check(app, id, Rc::new(move |_| if checked_work.get() { Ok(()) } else { Err("at home already".to_owned()) }));
    });
    let run = || context.update(|app| CommandDispatcher::run(id, &CommandArguments::default(), app));

    // Act
    let refused = run();

    // Assert
    let calls_when_refused = calls.get();
    let is_enabled = context.read(|app| CommandDispatcher::is_enabled(app, id));
    has_work.set(true);
    let completed = run();
    assert_eq!((refused, calls_when_refused), (CommandOutcome::Failed { message: "at home already".to_owned() }, 0));
    assert!(is_enabled, "its controls are drawn as usual");
    assert_eq!(context.read(StatusMessage::text).as_ref(), StatusMessage::READY);
    assert_eq!((completed, calls.get()), (CommandOutcome::Completed, 1));
}

/// The input of a command that can be told which document to act on.
const PATH_PARAMETERS: &[CommandParameter] = &[CommandParameter { name: "path", description: "The document.", kind: ParameterKind::Path, is_required: false }];

/// Covers UNDOREDO-061 and MENUBAR-030: an enablement answers for a button, a row or a key, which give no arguments. A run that
/// names what to act on is the handler's to accept or refuse.
#[test]
fn run_when_a_disabled_command_is_given_arguments_should_let_its_handler_decide() {
    // Arrange
    let context = TestAppContext::single();
    let id = CommandId::new("test.disabled");
    let handler: CommandHandler = Rc::new(|arguments, _| match arguments.get("path") {
        Some("/good.txt") => Ok(()),
        Some(_) | None => Err("refused by the handler".to_owned()),
    });
    context.update(|app| {
        CommandDispatcher::register(app, Command::new(id, "Undo").with_parameters(PATH_PARAMETERS), Some(handler)).expect("the id is new");
        CommandDispatcher::set_enablement(app, id, Rc::new(|_| false));
    });
    let run = |arguments: CommandArguments| context.update(|app| CommandDispatcher::run(id, &arguments, app));

    // Act
    let accepted = run(CommandArguments::default().with("path", "/good.txt"));
    let refused = run(CommandArguments::default().with("path", "/other.txt"));
    let unnamed = run(CommandArguments::default());

    // Assert
    assert_eq!(accepted, CommandOutcome::Completed);
    assert_eq!(refused, CommandOutcome::Failed { message: "refused by the handler".to_owned() });
    assert_eq!(unnamed, CommandOutcome::Failed { message: "Undo is disabled right now.".to_owned() });
    assert!(!context.read(|app| CommandDispatcher::is_enabled(app, id)), "controls still draw it disabled");
}

/// Covers FILECMD-025: a command's label is the one it was registered with, unless a label computed when it is drawn was
/// set for it.
#[test]
fn label_when_a_command_has_a_computed_label_or_none_should_return_the_one_that_applies_now() {
    // Arrange
    let context = TestAppContext::single();
    let plain = CommandId::new("test.plain");
    let naming = CommandId::new("test.naming");
    let unregistered = CommandId::new("test.unregistered");
    let name = Rc::new(Cell::new("Customer.cs"));
    let labelled_name = Rc::clone(&name);
    context
        .update(|app| {
            CommandDispatcher::register(app, Command::new(plain, "Save All"), None)?;
            CommandDispatcher::register(app, Command::new(naming, "Save Selected Items"), None)
        })
        .expect("the ids are new");
    let registered_label = context.read(|app| CommandDispatcher::label(app, naming));
    context.update(|app| CommandDispatcher::set_label(app, naming, Rc::new(move |_| format!("Save {}", labelled_name.get()).into())));

    // Act
    let before = context.read(|app| CommandDispatcher::label(app, naming));
    name.set("Order.cs");
    let after = context.read(|app| CommandDispatcher::label(app, naming));

    // Assert
    assert_eq!(registered_label.as_ref(), "Save Selected Items");
    assert_eq!(before.as_ref(), "Save Customer.cs");
    assert_eq!(after.as_ref(), "Save Order.cs", "the label is computed each time it is asked for");
    assert_eq!(context.read(|app| CommandDispatcher::label(app, plain)).as_ref(), "Save All", "other commands keep theirs");
    assert_eq!(context.read(|app| CommandDispatcher::label(app, unregistered)).as_ref(), "test.unregistered", "as a menu row of it shows");
}

#[test]
fn set_label_when_the_command_has_a_computed_label_already_should_replace_it() {
    // Arrange
    let context = TestAppContext::single();
    let id = CommandId::new("test.relabelled");
    context.update(|app| CommandDispatcher::register(app, Command::new(id, "Registered"), None)).expect("the id is new");
    context.update(|app| CommandDispatcher::set_label(app, id, Rc::new(|_| "First".into())));

    // Act
    context.update(|app| CommandDispatcher::set_label(app, id, Rc::new(|_| "Second".into())));

    // Assert
    assert_eq!(context.read(|app| CommandDispatcher::label(app, id)).as_ref(), "Second");
}

/// Covers NOTDONE-005 and AGENTS.md rule 30: a placeholder stands for a command that no feature brings yet, so it is never implemented.
#[test]
fn register_placeholder_when_no_feature_registers_the_id_should_list_the_command_as_not_implemented() {
    // Arrange
    let context = TestAppContext::single();
    let id = CommandId::new("test.git-changes");

    // Act
    let result = context.update(|app| CommandDispatcher::register_placeholder(app, Command::new(id, "Git Changes...").with_shortcut("Ctrl+0, Ctrl+G")));

    // Assert
    assert_eq!(result, Ok(()));
    let listed = context.read(|app| CommandDispatcher::command(app, id)).expect("the placeholder is registered");
    assert_eq!((listed.label, listed.shortcut), ("Git Changes...", Some("Ctrl+0, Ctrl+G")));
    assert_eq!(listed.availability, CommandAvailability::NotImplemented, "agents are told so too");
    assert!(!context.read(|app| CommandDispatcher::is_implemented(app, id)));
    assert_eq!(context.read(CommandDispatcher::commands).len(), 1);
    assert_eq!(context.read(|app| CommandDispatcher::label(app, id)).as_ref(), "Git Changes...");
    let outcome = context.update(|app| CommandDispatcher::run(id, &CommandArguments::default(), app));
    assert_eq!(outcome, CommandOutcome::NotImplemented { message: "Git Changes is not available in Rustide yet.".to_owned() });
}

/// Covers AGENTS.md rule 30 and DEBUGRUN-161: a command that names what stands in its way says it in its outcome and in the status bar.
#[test]
fn run_when_the_command_has_an_obstacle_should_say_what_it_is() {
    // Arrange
    let context = TestAppContext::single();
    let id = CommandId::new("test.detach");
    let command = Command::new(id, "Detach...").not_implemented().with_obstacle("The debugger cannot do it.");
    context.update(|app| CommandDispatcher::register(app, command, None)).expect("the id is new");

    // Act
    let outcome = context.update(|app| CommandDispatcher::run(id, &CommandArguments::default(), app));

    // Assert
    let message = "Detach is not available in Rustide yet. The debugger cannot do it.";
    assert_eq!(outcome, CommandOutcome::NotImplemented { message: message.to_owned() });
    assert_eq!(context.read(StatusMessage::text).as_ref(), message);
}

/// Covers NOTDONE-005 and AGENTS.md rule 30: a command that works only with an argument so far runs with it. Without it, as from a key or a menu row, it says
/// that it is not available, and its controls are marked.
#[test]
fn run_when_the_command_is_implemented_only_with_an_argument_should_do_nothing_without_it() {
    // Arrange
    let context = TestAppContext::single();
    let id = CommandId::new("test.rename");
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    let command = Command::new(id, "Rename...").with_parameters(NODE_PARAMETERS).implemented_only_with("node");
    let handler: CommandHandler = Rc::new(move |_, _| {
        counted.set(counted.get() + 1);
        Ok(())
    });
    context.update(|app| CommandDispatcher::register(app, command, Some(handler))).expect("the id is new");

    // Act
    let without = context.update(|app| CommandDispatcher::run(id, &CommandArguments::default(), app));
    let runs_without = runs.get();
    let with_it = context.update(|app| CommandDispatcher::run(id, &CommandArguments::default().with("node", "Hamper"), app));

    // Assert
    assert_eq!(without, CommandOutcome::NotImplemented { message: "Rename is not available in Rustide yet.".to_owned() });
    assert_eq!((runs_without, with_it, runs.get()), (0, CommandOutcome::Completed, 1));
    assert!(!context.read(|app| CommandDispatcher::is_implemented(app, id)), "the menu row stays marked");
}

/// One registration of the command `test.contested`, for the tests of placeholders.
type Registration = fn(&mut App) -> Result<(), CommandError>;

/// A case of two registrations: its name, the registrations in order, and the label, the shortcut and whether it is implemented of the command they leave.
type ReplacementCase = (&'static str, [Registration; 2], &'static str, Option<&'static str>, bool);

/// Registers the placeholder of `test.contested`.
fn placeholder(app: &mut App) -> Result<(), CommandError> {
    CommandDispatcher::register_placeholder(app, Command::new(CommandId::new("test.contested"), "Placeholder").with_shortcut("Ctrl+1").with_icon("wrench"))
}

/// Registers `test.contested` as a feature does that implements it.
fn feature(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(CommandId::new("test.contested"), "Feature").with_shortcut("Ctrl+2").with_parameters(NODE_PARAMETERS);
    CommandDispatcher::register(app, command, Some(Rc::new(|_, _| Ok(()))))
}

/// Registers `test.contested` as a feature does that lists it but does not implement it yet.
fn planned_feature(app: &mut App) -> Result<(), CommandError> {
    CommandDispatcher::register(app, Command::new(CommandId::new("test.contested"), "Planned").not_implemented(), None)
}

#[test]
fn register_when_a_placeholder_has_the_id_should_take_its_place_whichever_comes_first() {
    // Arrange
    let id = CommandId::new("test.contested");
    let cases: [ReplacementCase; 4] = [
        ("the placeholder first", [placeholder, feature], "Feature", Some("Ctrl+2"), true),
        ("the feature first", [feature, placeholder], "Feature", Some("Ctrl+2"), true),
        ("the placeholder first, then a feature that does not implement it yet", [placeholder, planned_feature], "Planned", None, false),
        ("a feature that does not implement it yet first", [planned_feature, placeholder], "Planned", None, false),
    ];

    for (case, registrations, label, shortcut, is_implemented) in cases {
        let context = TestAppContext::single();

        // Act
        let results = registrations.map(|registration| context.update(registration));

        // Assert
        assert_eq!(results, [Ok(()), Ok(())], "case: {case}");
        let commands = context.read(CommandDispatcher::commands);
        let [listed] = commands.as_slice() else { panic!("case: {case}: the command is listed once: {commands:?}") };
        assert_eq!((listed.label, listed.shortcut, listed.icon), (label, shortcut, None), "case: {case}: nothing of the placeholder is left");
        assert_eq!(context.read(|app| CommandDispatcher::command(app, id)).as_ref(), Some(listed), "case: {case}");
        assert_eq!(context.read(|app| CommandDispatcher::label(app, id)).as_ref(), label, "case: {case}");
        assert_eq!(context.read(|app| CommandDispatcher::is_implemented(app, id)), is_implemented, "case: {case}");
        let arguments = CommandArguments::default().with("node", "good");
        let outcome = context.update(|app| CommandDispatcher::run(id, &arguments, app));
        assert_eq!(outcome == CommandOutcome::Completed, is_implemented, "case: {case}: {outcome:?}");
    }
}

/// A placeholder gives way to one feature, not to two: a second registration is a mistake, with or without a placeholder around it.
#[test]
fn register_when_two_features_or_two_placeholders_have_the_id_should_fail_in_any_order() {
    // Arrange
    let id = CommandId::new("test.contested");
    let cases: [(&str, [Registration; 3], usize); 6] = [
        ("placeholder, feature, feature", [placeholder, feature, planned_feature], 2),
        ("feature, placeholder, feature", [feature, placeholder, planned_feature], 2),
        ("feature, feature, placeholder", [feature, planned_feature, placeholder], 1),
        ("placeholder, placeholder, feature", [placeholder, placeholder, feature], 1),
        ("placeholder, feature, placeholder", [placeholder, feature, placeholder], 2),
        ("feature, placeholder, placeholder", [feature, placeholder, placeholder], 2),
    ];

    for (case, registrations, failing) in cases {
        let context = TestAppContext::single();

        // Act
        let results = registrations.map(|registration| context.update(registration));

        // Assert
        let mut expected = [Ok(()), Ok(()), Ok(())];
        expected[failing] = Err(CommandError::DuplicateId { id });
        assert_eq!(results, expected, "case: {case}");
        assert_eq!(context.read(|app| CommandDispatcher::command(app, id)).map(|command| command.label), Some("Feature"), "case: {case}: the first one stays");
        assert!(context.read(|app| CommandDispatcher::is_implemented(app, id)), "case: {case}");
    }
}

/// Covers ADR 0006, point 5.
#[test]
fn add_permission_when_features_add_theirs_should_keep_one_list_without_duplicates() {
    // Arrange
    let context = TestAppContext::single();
    let before = context.read(CommandDispatcher::permissions);
    let run = AgentPermission { name: "Run Programs", description: "Runs code of the solution." };
    let commit = AgentPermission { name: "Commit", description: "Changes the history." };

    // Act
    let results = context.update(|app| [run, commit, run].map(|permission| CommandDispatcher::add_permission(app, permission)));

    // Assert
    assert_eq!(before, []);
    assert_eq!(results, [Ok(()), Ok(()), Err(CommandError::DuplicatePermission { name: "Run Programs" })]);
    assert_eq!(context.read(CommandDispatcher::permissions), [run, commit]);
}

/// Covers ADR 0006, points 2 and 7: people are never asked for a permission, so menus, keys and buttons run these commands as any other.
#[test]
fn run_when_agents_may_not_run_the_command_should_run_it() {
    // Arrange
    const COMMIT: AgentPermission = AgentPermission { name: "Commit", description: "Changes the history." };
    let id = CommandId::new("test.commit");

    for access in [AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]), AgentAccess::UserOnly { reason: "Only the user can do this." }] {
        let context = TestAppContext::single();
        let runs = Rc::new(Cell::new(0));
        let handler_runs = Rc::clone(&runs);
        let handler: CommandHandler = Rc::new(move |_, _| {
            handler_runs.set(handler_runs.get() + 1);
            Ok(())
        });
        context.update(|app| CommandDispatcher::register(app, Command::new(id, "Commit").with_agent_access(access), Some(handler))).expect("the id is new");

        // Act
        let outcome = context.update(|app| CommandDispatcher::run(id, &CommandArguments::default(), app));

        // Assert
        assert_eq!((outcome, runs.get()), (CommandOutcome::Completed, 1), "access: {access:?}");
        assert!(context.read(|app| CommandDispatcher::is_enabled(app, id) && CommandDispatcher::is_implemented(app, id)), "access: {access:?}");
    }
}

/// A permission of the tests of what agents need.
const COMMIT: AgentPermission = AgentPermission { name: "Commit", description: "Changes the history." };

/// Another permission of these tests.
const PUSH: AgentPermission = AgentPermission { name: "Push", description: "Sends commits to others." };

/// What a command of these tests needs when its argument `push` is `yes`.
const FOR_PUSH: PermissionNeed = PermissionNeed::ForArgument { permission: &PUSH, parameter: "push", values: &["yes"] };

/// Covers ADR 0006, points 2 and 7: what a command needs whenever it runs, or for some of its arguments, stays as it was registered, whatever is set later.
#[test]
fn agent_needs_when_the_access_is_fixed_should_follow_the_registration_and_nothing_else() {
    // Arrange
    let context = TestAppContext::single();
    let pushing = CommandArguments::default().with("push", "yes");
    let cases = [
        ("harmless", AgentAccess::Harmless, CommandArguments::default(), Ok(vec![])),
        ("always", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]), CommandArguments::default(), Ok(vec![&COMMIT])),
        ("for another argument", AgentAccess::NeedsPermissions(&[FOR_PUSH]), CommandArguments::default(), Ok(vec![])),
        ("two", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT), FOR_PUSH]), pushing, Ok(vec![&COMMIT, &PUSH])),
        ("user only", AgentAccess::UserOnly { reason: "Only the user can." }, CommandArguments::default(), Err("Only the user can.")),
    ];

    for (id, access, arguments, expected) in cases {
        let command = Command::new(CommandId::new(id), id).with_agent_access(access);
        context.update(|app| CommandDispatcher::register(app, command.clone(), None)).expect("the id is new");
        context.update(|app| CommandDispatcher::set_agent_needs(app, command.id, Rc::new(|_, _| Ok(Vec::new()))));

        // Act
        let needs = context.read(|app| CommandDispatcher::agent_needs(app, &command, &arguments));

        // Assert
        assert_eq!(needs, expected, "case: {id}");
    }
}

/// Covers RESTORE-048 and ADR 0006, points 2 and 7: what a feature says beside the registration is needed as well, takes nothing of that away, and opens no
/// command that is for the user only.
#[test]
fn agent_needs_when_a_feature_adds_needs_should_have_them_behind_the_registered_ones() {
    // Arrange
    let context = TestAppContext::single();
    let cases = [
        ("harmless", AgentAccess::Harmless, Ok(vec![])),
        ("always", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]), Ok(vec![&COMMIT, &PUSH])),
        ("for another argument", AgentAccess::NeedsPermissions(&[FOR_PUSH]), Ok(vec![&PUSH])),
        ("user only", AgentAccess::UserOnly { reason: "Only the user can." }, Err("Only the user can.")),
    ];

    for (id, access, expected) in cases {
        let command = Command::new(CommandId::new(id), id).with_agent_access(access);
        context.update(|app| CommandDispatcher::register(app, command.clone(), None)).expect("the id is new");
        context.update(|app| CommandDispatcher::set_further_agent_needs(app, command.id, Rc::new(|_, _| Ok(vec![&PUSH]))));

        // Act
        let needs = context.read(|app| CommandDispatcher::agent_needs(app, &command, &CommandArguments::default()));

        // Assert
        assert_eq!(needs, expected, "case: {id}");
    }
}

/// Covers QUESTION-062 and ADR 0006, point 4: a command whose danger depends on what Rustide is doing says so each time it is asked.
#[test]
fn agent_needs_when_the_access_depends_on_the_state_should_ask_the_feature_every_time() {
    // Arrange
    let context = TestAppContext::single();
    let command = Command::new(CommandId::new("test.answer"), "Answer").with_agent_access(AgentAccess::DependsOnState { explanation: "It depends." });
    context.update(|app| CommandDispatcher::register(app, command.clone(), None)).expect("the id is new");
    let current: Rc<Cell<Option<&'static AgentPermission>>> = Rc::default();
    let asked = Rc::clone(&current);
    context.update(|app| {
        let needs = Rc::new(move |arguments: &CommandArguments, _: &App| match (arguments.get("answer"), asked.get()) {
            (Some("cancel"), _) => Ok(Vec::new()),
            (_, Some(permission)) => Ok(vec![permission]),
            (_, None) => Err("Only the user can."),
        });
        CommandDispatcher::set_agent_needs(app, command.id, needs);
    });
    let needs_of = |answer: &str| context.read(|app| CommandDispatcher::agent_needs(app, &command, &CommandArguments::default().with("answer", answer)));

    // Act
    let user_only = needs_of("go-on");
    current.set(Some(&PUSH));
    let dangerous = needs_of("go-on");
    let harmless = needs_of("cancel");

    // Assert
    assert_eq!((user_only, dangerous, harmless), (Err("Only the user can."), Ok(vec![&PUSH]), Ok(vec![])));
}

/// Covers ADR 0006, point 3: a forgotten registration closes the command to agents instead of opening it.
#[test]
fn agent_needs_when_nothing_says_what_the_state_needs_should_refuse_agents() {
    // Arrange
    let context = TestAppContext::single();
    let command = Command::new(CommandId::new("test.answer"), "Answer").with_agent_access(AgentAccess::DependsOnState { explanation: "It depends." });
    context.update(|app| CommandDispatcher::register(app, command.clone(), None)).expect("the id is new");

    // Act
    let needs = context.read(|app| CommandDispatcher::agent_needs(app, &command, &CommandArguments::default()));

    // Assert
    assert!(needs.is_err_and(|reason| !reason.is_empty()));
}

/// Covers QUESTION-060 and QUESTION-065: a command finds out for whom it runs, also when it was run by another command.
#[test]
fn origin_when_commands_run_should_name_the_one_who_ran_the_first() {
    // Arrange
    let context = TestAppContext::single();
    let (outer, inner) = (CommandId::new("test.outer"), CommandId::new("test.inner"));
    let seen: Rc<Cell<Option<CommandOrigin>>> = Rc::default();
    let seen_by_inner = Rc::clone(&seen);
    context.update(|app| {
        let inner_handler: CommandHandler = Rc::new(move |_, handler_app| {
            seen_by_inner.set(Some(CommandDispatcher::origin(handler_app)));
            Err("a failure must not leave the origin behind".to_owned())
        });
        let outer_handler: CommandHandler = Rc::new(move |_, handler_app| {
            CommandDispatcher::run(inner, &CommandArguments::default(), handler_app);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(inner, "Inner"), Some(inner_handler)).expect("the id is new");
        CommandDispatcher::register(app, Command::new(outer, "Outer"), Some(outer_handler)).expect("the id is new");
    });
    let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));
    let run = |app: &mut App| CommandDispatcher::run(outer, &CommandArguments::default(), app);

    // Act
    let by_a_person = context.update(|app| (run(app), seen.take(), CommandDispatcher::origin(app)));
    let by_an_agent = context.update(|app| (CommandDispatcher::run_for(app, agent, run), seen.take(), CommandDispatcher::origin(app)));

    // Assert
    assert_eq!(by_a_person, (CommandOutcome::Completed, Some(CommandOrigin::User), CommandOrigin::Rustide));
    assert_eq!(by_an_agent, (CommandOutcome::Completed, Some(agent), CommandOrigin::Rustide), "nobody has caused what happens after the command");
}

/// Who runs a command in the tests of what is for the user only: an agent with a connection of its own, and one whose connection is not known.
const AGENTS: [CommandOrigin; 2] = [CommandOrigin::Agent(Some(AgentConnectionId::new(7))), CommandOrigin::Agent(None)];

/// Why no agent may run [`PROTECTED`].
const USER_ONLY_REASON: &str = "Only the user can do this.";

/// A command for the user only.
const PROTECTED: CommandId = CommandId::new("test.protected");

/// A command that agents may run and that runs [`PROTECTED`] and then [`AFTERWARDS`].
const DETOUR: CommandId = CommandId::new("test.detour");

/// A harmless command.
const AFTERWARDS: CommandId = CommandId::new("test.afterwards");

/// Registers [`PROTECTED`] with `access`, [`DETOUR`] and [`AFTERWARDS`]. Returns how often the first and the last ran.
fn register_detour(app: &mut App, access: AgentAccess) -> [Rc<Cell<u32>>; 2] {
    let counts: [Rc<Cell<u32>>; 2] = Default::default();
    let [protected, afterwards] = counts.clone().map(|count| -> CommandHandler {
        Rc::new(move |_, _| {
            count.set(count.get() + 1);
            Ok(())
        })
    });
    let detour: CommandHandler = Rc::new(|_, handler_app| {
        CommandDispatcher::run(PROTECTED, &CommandArguments::default(), handler_app);
        CommandDispatcher::run(AFTERWARDS, &CommandArguments::default(), handler_app);
        Ok(())
    });
    for (command, handler) in [
        (Command::new(PROTECTED, "Protected").with_agent_access(access), protected),
        (Command::new(DETOUR, "Detour"), detour),
        (Command::new(AFTERWARDS, "Afterwards"), afterwards),
    ] {
        CommandDispatcher::register(app, command, Some(handler)).expect("the id is new");
    }
    StatusMessage::set(app, "untouched");
    counts
}

/// Covers OPTIONS-080 and ADR 0006, point 7: what is for the user only does not run for an agent, whichever way it is run, the agent hears why, and nothing
/// else shows that it tried.
#[test]
fn run_when_an_agent_is_behind_it_should_refuse_what_is_for_the_user_only() {
    let depends = AgentAccess::DependsOnState { explanation: "It depends." };
    for agent in AGENTS {
        for access in [AgentAccess::UserOnly { reason: USER_ONLY_REASON }, depends] {
            // Arrange
            let context = TestAppContext::single();
            let [protected, _] = context.update(|app| register_detour(app, access));
            context.update(|app| CommandDispatcher::set_agent_needs(app, PROTECTED, Rc::new(|_, _| Err(USER_ONLY_REASON))));

            // Act
            let outcomes = context.update(|app| {
                CommandDispatcher::run_for(app, agent, |agent_app| {
                    [CommandArguments::default(), CommandArguments::default().with("unknown", "1")]
                        .map(|arguments| CommandDispatcher::run(PROTECTED, &arguments, agent_app))
                })
            });

            // Assert
            let refused = CommandOutcome::Failed { message: format!("This did not run. {USER_ONLY_REASON}") };
            assert_eq!(outcomes, [refused.clone(), refused.clone()], "{agent:?}, {access:?}");
            let detour = context
                .update(|app| CommandDispatcher::run_for(app, agent, |agent_app| CommandDispatcher::run(DETOUR, &CommandArguments::default(), agent_app)));
            assert_eq!(detour, refused, "a command must not look as if all of it had run: {agent:?}, {access:?}");
            assert_eq!(protected.get(), 0, "{agent:?}, {access:?}");
        }
    }
}

/// Covers MCPOPTIONS-043: a feature that finds out later that a permission is missing tells the agent the same as a command that is refused at once.
#[test]
fn permission_refusal_when_called_should_say_what_a_refused_command_says() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| register_detour(app, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)])));

    // Act
    let message = permission_refusal(&READ_PROGRAM_OUTPUT);

    // Assert
    let [agent, _] = AGENTS;
    let run = |app: &mut App| CommandDispatcher::run(PROTECTED, &CommandArguments::default(), app);
    assert!(message.contains(READ_PROGRAM_OUTPUT.name), "{message}");
    assert_eq!(context.update(|app| CommandDispatcher::run_for(app, agent, run)), CommandOutcome::Failed { message });
}

/// Covers OPTIONS-080: a refusal belongs to the command that led to it. The next one goes on as usual, and the user's status bar says nothing.
#[test]
fn run_when_an_agent_was_refused_before_should_run_the_next_command() {
    // Arrange
    let context = TestAppContext::single();
    let [protected, afterwards] = context.update(|app| register_detour(app, AgentAccess::UserOnly { reason: USER_ONLY_REASON }));
    let run = |id: CommandId| {
        let [agent, _] = AGENTS;
        context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| CommandDispatcher::run(id, &CommandArguments::default(), agent_app)))
    };

    // Act
    let detour = run(DETOUR);
    let next = run(AFTERWARDS);

    // Assert
    assert!(matches!(detour, CommandOutcome::Failed { .. }), "{detour:?}");
    assert_eq!(next, CommandOutcome::Completed);
    assert_eq!((protected.get(), afterwards.get()), (0, 2), "what the detour does besides is harmless");
    assert_eq!(context.read(StatusMessage::text).as_ref(), "untouched");
}

/// Covers OPTIONS-085 and ADR 0006, point 2: for a person and for Rustide itself the same commands run.
#[test]
fn run_when_no_agent_is_behind_it_should_run_what_is_for_the_user_only() {
    for origin in [None, Some(CommandOrigin::User), Some(CommandOrigin::Rustide)] {
        // Arrange
        let context = TestAppContext::single();
        let [protected, _] = context.update(|app| register_detour(app, AgentAccess::UserOnly { reason: USER_ONLY_REASON }));
        let run = |app: &mut App| [PROTECTED, DETOUR].map(|id| CommandDispatcher::run(id, &CommandArguments::default(), app));

        // Act
        let outcomes = context.update(|app| match origin {
            Some(origin) => CommandDispatcher::run_for(app, origin, run),
            None => run(app),
        });

        // Assert
        assert_eq!((outcomes, protected.get()), ([CommandOutcome::Completed, CommandOutcome::Completed], 2), "{origin:?}");
    }
}

/// A log that keeps the fields of each event as text.
#[derive(Debug, Clone, Default)]
struct KeptLog(Arc<Mutex<Vec<String>>>);

impl Subscriber for KeptLog {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut text = FieldText::default();
        event.record(&mut text);
        self.0.lock().push(text.0);
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

/// The fields of an event, one after the other.
#[derive(Debug, Default)]
struct FieldText(String);

impl Visit for FieldText {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        write!(self.0, "{field}={value:?};").expect("text takes everything");
    }
}

/// Covers the log note of MCPOPTIONS-053: each refusal is noted once with the command and the reason, and what is allowed is not.
#[test]
fn run_when_an_agent_is_refused_should_note_it_in_the_log() {
    for (origin, count) in [(AGENTS[0], 1), (CommandOrigin::User, 0)] {
        // Arrange
        let context = TestAppContext::single();
        context.update(|app| register_detour(app, AgentAccess::UserOnly { reason: USER_ONLY_REASON }));
        let log = KeptLog::default();
        let run = |app: &mut App| CommandDispatcher::run(PROTECTED, &CommandArguments::default(), app);

        // Act
        with_default(log.clone(), || context.update(|app| CommandDispatcher::run_for(app, origin, run)));

        // Assert
        let notes: Vec<String> = log.0.lock().iter().filter(|note| note.contains("refused")).cloned().collect();
        assert_eq!(notes.len(), count, "{origin:?}: {notes:?}");
        assert!(notes.iter().all(|note| note.contains(&PROTECTED.to_string()) && note.contains(USER_ONLY_REASON)), "{notes:?}");
    }
}

/// Covers ADR 0006, point 5: the permissions that somebody names for an agent's run count for it, inside another command too, and for nothing after it.
#[test]
fn run_with_permissions_when_it_has_ended_should_leave_nothing_on() {
    /// The permission that the protected command needs.
    const MAIL: AgentPermission = AgentPermission { name: "Send Mail", description: "Agents may send mail in your name." };
    for agent in AGENTS {
        // Arrange
        let context = TestAppContext::single();
        let [protected, _] = context.update(|app| register_detour(app, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&MAIL)])));
        let run = |app: &mut App| [PROTECTED, DETOUR].map(|id| CommandDispatcher::run(id, &CommandArguments::default(), app));

        // Act
        let allowed = context.update(|app| CommandDispatcher::run_with_permissions(app, agent, [MAIL.name].into(), run));
        let count = protected.get();
        let afterwards = context.update(|app| CommandDispatcher::run_for(app, agent, run));

        // Assert
        assert_eq!((allowed, count), ([CommandOutcome::Completed, CommandOutcome::Completed], 2), "{agent:?}");
        assert!(afterwards.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{agent:?}: {afterwards:?}");
        assert_eq!(protected.get(), 2, "{agent:?}");
    }
}

/// Covers QUICKFIND-037: what a command of the user ends is ended before the command does its work, also when the command cannot run. An agent ends nothing.
#[test]
fn listen_to_user_commands_when_commands_run_should_be_told_of_those_of_the_user_first() {
    // Arrange
    let context = TestAppContext::single();
    let (working, missing) = (CommandId::new("test.working"), CommandId::new("test.missing"));
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let (told, worked) = (Rc::clone(&log), Rc::clone(&log));

    context.update(|app| {
        let handler: CommandHandler = Rc::new(move |_, _| {
            worked.borrow_mut().push("work".to_owned());
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(working, "Work"), Some(handler)).expect("the id is free");
        CommandDispatcher::listen_to_user_commands(app, Rc::new(move |id, _| told.borrow_mut().push(id.as_str().to_owned())));
        let arguments = CommandArguments::default();

        // Act
        CommandDispatcher::run(working, &arguments, app);
        CommandDispatcher::run(missing, &arguments, app);
        for origin in [CommandOrigin::Agent(None), CommandOrigin::Rustide] {
            CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(working, &arguments, origin_app));
        }
    });

    // Assert
    assert_eq!(*log.borrow(), ["test.working", "work", "test.missing", "work", "work"]);
}

/// Covers DEBUGRUN-082 (Why a command failed): a person gets the reason, also from a command that runs the one that fails, and the status bar gives an agent
/// nothing of it. An agent gets the words that name the permission. The next command with the same words of its own is told to everybody.
#[test]
fn reason_for_when_a_command_fails_should_tell_only_the_person() {
    const REASON: &str = "\"token7413\" is no name.";
    // Arrange
    let context = TestAppContext::single();
    let (inner, outer, open) = (CommandId::new("test.inner"), CommandId::new("test.outer"), CommandId::new("test.open"));
    let fail: CommandHandler = Rc::new(|_, app| Err(CommandDispatcher::reason_for(app, Guarded::new(REASON.to_owned(), Some(&READ_PROGRAM_OUTPUT)))));
    let pass_on: CommandHandler = Rc::new(move |_, app| match CommandDispatcher::run(inner, &CommandArguments::default(), app) {
        CommandOutcome::Failed { message } => Err(message),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => Err("the inner command did not fail".to_owned()),
    });
    let fail_openly: CommandHandler = Rc::new(|_, _| Err(REASON.to_owned()));
    context.update(|app| {
        for (id, handler) in [(inner, fail), (outer, pass_on), (open, fail_openly)] {
            CommandDispatcher::register(app, Command::new(id, "Test"), Some(handler)).expect("the id is new");
        }
    });
    let as_agent = |app: &mut App, work: &dyn Fn(&mut App) -> String| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| work(agent_app))
    };

    for id in [inner, outer] {
        // Act
        let (of_person, shown, read) = context.update(|app| {
            StatusMessage::set(app, "Saved");
            let outcome = CommandDispatcher::run(id, &CommandArguments::default(), app);
            (outcome, StatusMessage::text(app), as_agent(app, &|agent_app| StatusMessage::text_for_reader(agent_app).to_string()))
        });
        let run_as_agent = |agent_app: &mut App| match CommandDispatcher::run(id, &CommandArguments::default(), agent_app) {
            CommandOutcome::Failed { message } => message,
            // Only the form for debugging of a failure leaves out what it says.
            other @ (CommandOutcome::Completed
            | CommandOutcome::Started { .. }
            | CommandOutcome::Asked { .. }
            | CommandOutcome::NotImplemented { .. }
            | CommandOutcome::Unknown) => format!("{other:?}"),
        };
        let of_agent = context.update(|app| as_agent(app, &run_as_agent));

        // Assert
        assert_eq!(of_person, CommandOutcome::Failed { message: REASON.to_owned() }, "{id}");
        assert_eq!((shown.as_ref(), read.as_str()), (REASON, "Saved"), "{id}");
        assert!(of_agent.contains(READ_PROGRAM_OUTPUT.name) && !of_agent.contains("token7413"), "{id}: {of_agent}");
    }
    let read_openly = context.update(|app| {
        CommandDispatcher::run(open, &CommandArguments::default(), app);
        as_agent(app, &|agent_app| StatusMessage::text_for_reader(agent_app).to_string())
    });
    assert_eq!(read_openly, REASON);
}

/// Covers COMPARE-105: a reason with another text for agents is told whoever runs the command as it is, and the status bar tells agents the other one. The same
/// holds when the reason is told later than the command ran, and no longer for another reason.
#[test]
fn reason_by_reader_when_a_command_fails_should_show_agents_the_other_text() {
    const REASON: &str = "Quagga.cs is not among them.";
    // Arrange
    let context = TestAppContext::single();
    let id = CommandId::new("test.fails");
    let fail: CommandHandler = Rc::new(|_, app| Err(CommandDispatcher::reason_by_reader(app, TextByReader::new(REASON).or_for_agents("Nothing was changed."))));
    let read = |app: &mut App| {
        let told = CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StatusMessage::text_for_reader(agent_app));
        [StatusMessage::text(app), told]
    };

    // Act
    let (outcome, at_once, later, other) = context.update(|app| {
        CommandDispatcher::register(app, Command::new(id, "Test"), Some(fail)).expect("the id is new");
        let outcome = CommandDispatcher::run(id, &CommandArguments::default(), app);
        let at_once = read(app);
        StatusMessage::set(app, StatusMessage::READY);
        CommandDispatcher::tell_reason(app, REASON.to_owned());
        let later = read(app);
        CommandDispatcher::tell_reason(app, "Another reason.".to_owned());
        (outcome, at_once, later, read(app))
    });

    // Assert
    assert_eq!(outcome, CommandOutcome::Failed { message: REASON.to_owned() });
    assert_eq!([at_once, later], [[REASON, "Nothing was changed."], [REASON, "Nothing was changed."]]);
    assert_eq!(other, ["Another reason.", "Another reason."]);
}

/// Covers REFS-056 and FILEOP-217: when the reason of a command that failed names a file, a person reads it, also from a command that runs the one that
/// fails. An agent reads it in the status bar only when it may use the file, and otherwise the sentence without names.
#[test]
fn reason_naming_files_when_a_command_fails_should_tell_the_name_to_whoever_may_use_the_file() {
    const REASON: &str = "Quagga.cs is there already.";
    for is_outside in [true, false] {
        // Arrange
        let context = TestAppContext::single();
        let (inner, outer) = (CommandId::new("test.inner"), CommandId::new("test.outer"));
        let files = if is_outside { vec![env::temp_dir().join("Quagga.cs")] } else { Vec::new() };
        let fail: CommandHandler = Rc::new(move |_, app| {
            // What was said before of another reason does not count.
            CommandDispatcher::reason_about_frame(app, REASON.to_owned(), Some(Path::new("Other.cs")));
            Err(CommandDispatcher::reason_naming_files(app, REASON.to_owned(), files.clone(), "It was not added."))
        });
        let pass_on: CommandHandler = Rc::new(move |_, app| {
            CommandDispatcher::run(inner, &CommandArguments::default(), app);
            Err(REASON.to_owned())
        });
        context.update(|app| {
            for (id, handler) in [(inner, fail), (outer, pass_on)] {
                CommandDispatcher::register(app, Command::new(id, "Test"), Some(handler)).expect("the id is new");
            }
        });

        for id in [inner, outer] {
            // Act
            let (outcome, shown, told) = context.update(|app| {
                let outcome = CommandDispatcher::run(id, &CommandArguments::default(), app);
                let told = CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StatusMessage::text_for_reader(agent_app));
                (outcome, StatusMessage::text(app), told)
            });

            // Assert
            assert_eq!(outcome, CommandOutcome::Failed { message: REASON.to_owned() }, "outside: {is_outside}, {id}");
            assert_eq!(shown, REASON, "outside: {is_outside}, {id}");
            assert_eq!(told, if is_outside { "It was not added." } else { REASON }, "outside: {is_outside}, {id}");
        }
    }
}
