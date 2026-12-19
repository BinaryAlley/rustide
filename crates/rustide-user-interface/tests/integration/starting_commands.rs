//! Integration tests for commands that start an operation, which goes on after the command has returned (GITBASE-082, BUILDBASE-051, FILEOP-213), and for
//! disabled commands that say why they cannot run.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{App, TestAppContext};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandHandler, MaybeStartingCommandHandler, StartingCommandHandler, StatusMessage};

/// The command most of these tests run.
const FETCH: CommandId = CommandId::new("test.fetch");

/// The parameters of [`FETCH`]: one that may be left out.
const FETCH_PARAMETERS: &[CommandParameter] = &[CommandParameter { name: "remote", description: "The remote.", kind: ParameterKind::Text, is_required: false }];

/// The status bar text before a command runs.
const UNTOUCHED: &str = "Untouched";

/// The number of the first operation the fake feature starts.
const FIRST_OPERATION: u64 = 41;

/// The remotes of the operations that were started, in order.
type Started = Rc<RefCell<Vec<Option<String>>>>;

/// Returns [`FETCH`] as a feature registers it.
const fn fetch() -> Command {
    Command::new(FETCH, "Fetch...").with_parameters(FETCH_PARAMETERS)
}

/// Returns a handler that starts an operation with a number of its own each time and notes its remote in `started`, and that cannot start one for the remote
/// "gone".
fn starting_handler(started: &Started) -> StartingCommandHandler {
    let noted = Rc::clone(started);
    let next = Cell::new(FIRST_OPERATION);
    Rc::new(move |arguments: &CommandArguments, _: &mut App| {
        let remote = arguments.get("remote").map(str::to_owned);
        if remote.as_deref() == Some("gone") {
            return Err("there is no remote gone".to_owned());
        }
        noted.borrow_mut().push(remote);
        Ok(next.replace(next.get() + 1))
    })
}

/// Returns an app in which [`FETCH`] starts operations, and what it started.
fn app_with_fetch() -> Result<(TestAppContext, Started), CommandError> {
    let context = TestAppContext::single();
    let started = Started::default();
    let handler = starting_handler(&started);
    context.update(|app| {
        StatusMessage::set(app, UNTOUCHED);
        CommandDispatcher::register_starting(app, fetch(), handler)
    })?;
    Ok((context, started))
}

/// Runs `id` as a person does, with `arguments`.
fn run(context: &TestAppContext, id: CommandId, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    context.update(|app| CommandDispatcher::run(id, &arguments, app))
}

/// Returns the text in the status bar.
fn status(context: &TestAppContext) -> String {
    context.read(StatusMessage::text).to_string()
}

/// Covers GITBASE-082, BUILDBASE-051 and FILEOP-213: the outcome says that an operation has started, with its number, not that the command is done. What the
/// status bar says about the operation is up to the feature.
#[test]
fn run_when_the_command_starts_an_operation_should_return_its_number_and_not_say_it_is_done() {
    // Arrange
    let (context, started) = app_with_fetch().expect("the id is new");

    // Act
    let first = run(&context, FETCH, &[("remote", "origin")]);
    let second = run(&context, FETCH, &[]);

    // Assert
    assert_eq!(first, CommandOutcome::Started { operation: FIRST_OPERATION });
    assert_eq!(second, CommandOutcome::Started { operation: FIRST_OPERATION + 1 });
    assert_eq!(*started.borrow(), [Some("origin".to_owned()), None]);
    assert_eq!(status(&context), UNTOUCHED);
}

/// An operation that did not start has no number: the outcome is that of any other command that failed, in the status bar as well.
#[test]
fn run_when_the_operation_cannot_start_should_fail_with_the_reason() {
    // Arrange
    let (context, started) = app_with_fetch().expect("the id is new");

    // Act
    let outcome = run(&context, FETCH, &[("remote", "gone")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Failed { message: "there is no remote gone".to_owned() });
    assert_eq!(status(&context), "there is no remote gone");
    assert_eq!(*started.borrow(), Vec::<Option<String>>::new());
}

#[test]
fn run_when_an_argument_of_a_starting_command_is_wrong_should_start_nothing() {
    // Arrange
    let (context, started) = app_with_fetch().expect("the id is new");

    // Act
    let outcome = run(&context, FETCH, &[("branch", "main")]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("branch")), "{outcome:?}");
    assert_eq!(*started.borrow(), Vec::<Option<String>>::new());
}

/// A command that starts an operation is drawn as implemented and takes the place of a placeholder, like any other command with a handler (NOTDONE-005).
#[test]
fn register_starting_when_a_placeholder_has_the_id_should_implement_the_command() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| CommandDispatcher::register_placeholder(app, Command::new(FETCH, "Later"))).expect("the placeholder is new");
    let was_implemented = context.read(|app| CommandDispatcher::is_implemented(app, FETCH));
    let started = Started::default();
    let handler = starting_handler(&started);

    // Act
    context.update(|app| CommandDispatcher::register_starting(app, fetch(), handler)).expect("only a placeholder has the id");

    // Assert
    assert!(!was_implemented);
    assert!(context.read(|app| CommandDispatcher::is_implemented(app, FETCH) && CommandDispatcher::is_enabled(app, FETCH)));
    assert_eq!(context.read(|app| CommandDispatcher::label(app, FETCH)).as_ref(), "Fetch...");
    assert_eq!(run(&context, FETCH, &[]), CommandOutcome::Started { operation: FIRST_OPERATION });
}

#[test]
fn run_when_a_starting_command_is_registered_as_not_implemented_should_start_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let started = Started::default();
    let handler = starting_handler(&started);
    context.update(|app| CommandDispatcher::register_starting(app, fetch().not_implemented(), handler)).expect("the id is new");

    // Act
    let outcome = run(&context, FETCH, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{outcome:?}");
    assert!(!context.read(|app| CommandDispatcher::is_implemented(app, FETCH)));
    assert_eq!(*started.borrow(), Vec::<Option<String>>::new());
}

/// Both kinds of handler share the identifiers: whoever registers first keeps the command.
#[test]
fn register_starting_when_the_id_is_taken_should_fail_and_keep_the_first_command() {
    for is_starting_first in [true, false] {
        // Arrange
        let context = TestAppContext::single();
        let started = Started::default();
        let starting = starting_handler(&started);
        let plain: CommandHandler = Rc::new(|_, _| Ok(()));

        // Act
        let (first, second) = context.update(|app| {
            if is_starting_first {
                let first = CommandDispatcher::register_starting(app, fetch(), starting);
                (first, CommandDispatcher::register(app, fetch(), Some(plain)))
            } else {
                let first = CommandDispatcher::register(app, fetch(), Some(plain));
                (first, CommandDispatcher::register_starting(app, fetch(), starting))
            }
        });

        // Assert
        let expected = if is_starting_first { CommandOutcome::Started { operation: FIRST_OPERATION } } else { CommandOutcome::Completed };
        assert_eq!((first, second), (Ok(()), Err(CommandError::DuplicateId { id: FETCH })), "starting first: {is_starting_first}");
        assert_eq!(run(&context, FETCH, &[]), expected, "starting first: {is_starting_first}");
    }
}

/// Covers GITBASE-030 and FILEOP-004: a disabled command is still drawn disabled and runs silently, but its outcome gives the reason of its run check, such as
/// which operation is running. It holds for both kinds of handler.
#[test]
fn run_when_a_disabled_command_has_a_run_check_that_says_why_should_fail_silently_with_that_reason() {
    // Arrange
    let (context, started) = app_with_fetch().expect("the id is new");
    let plain = CommandId::new("test.plain");
    let calls = Rc::new(Cell::new(0));
    let handler_calls = Rc::clone(&calls);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_calls.set(handler_calls.get() + 1);
        Ok(())
    });
    context.update(|app| CommandDispatcher::register(app, Command::new(plain, "Plain"), Some(handler))).expect("the id is new");
    let is_busy = Rc::new(Cell::new(true));
    for id in [FETCH, plain] {
        let (enabled_busy, checked_busy) = (Rc::clone(&is_busy), Rc::clone(&is_busy));
        context.update(|app| {
            CommandDispatcher::set_enablement(app, id, Rc::new(move |_| !enabled_busy.get()));
            CommandDispatcher::set_run_check(app, id, Rc::new(move |_| if checked_busy.get() { Err("Push is running.".to_owned()) } else { Ok(()) }));
        });
    }

    // Act
    let refused = [FETCH, plain].map(|id| run(&context, id, &[]));

    // Assert
    let was_enabled = context.read(|app| [FETCH, plain].map(|id| CommandDispatcher::is_enabled(app, id)));
    assert_eq!(refused, [CommandOutcome::Failed { message: "Push is running.".to_owned() }, CommandOutcome::Failed { message: "Push is running.".to_owned() }]);
    assert_eq!(was_enabled, [false, false], "the controls stay drawn as disabled");
    assert_eq!((started.borrow().len(), calls.get()), (0, 0));
    assert_eq!(status(&context), UNTOUCHED);
    is_busy.set(false);
    let allowed = [FETCH, plain].map(|id| run(&context, id, &[]));
    assert_eq!(allowed, [CommandOutcome::Started { operation: FIRST_OPERATION }, CommandOutcome::Completed]);
}

/// A run check that has nothing to say about a disabled command does not make it run: the outcome says in general that it is disabled.
#[test]
fn run_when_a_disabled_command_has_a_run_check_without_a_reason_should_say_that_it_is_disabled() {
    // Arrange
    let (context, started) = app_with_fetch().expect("the id is new");
    context.update(|app| {
        CommandDispatcher::set_enablement(app, FETCH, Rc::new(|_| false));
        CommandDispatcher::set_run_check(app, FETCH, Rc::new(|_| Ok(())));
    });

    // Act
    let outcome = run(&context, FETCH, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Failed { message: "Fetch is disabled right now.".to_owned() });
    assert_eq!(*started.borrow(), Vec::<Option<String>>::new());
    assert_eq!(status(&context), UNTOUCHED);
}

/// Covers FILEOP-210 and FILEOP-213: the outcome of a command that starts an operation only with some arguments says which of the two it was.
#[test]
fn register_maybe_starting_when_run_should_say_whether_an_operation_started() {
    // Arrange
    let context = TestAppContext::single();
    let handler: MaybeStartingCommandHandler = Rc::new(|arguments, _| match arguments.get("remote") {
        Some("gone") => Err("there is no remote gone".to_owned()),
        Some(_) => Ok(Some(FIRST_OPERATION)),
        None => Ok(None),
    });
    context.update(|app| CommandDispatcher::register_maybe_starting(app, fetch(), Rc::clone(&handler))).expect("the id is new");
    let cases = [
        (&[("remote", "origin")][..], CommandOutcome::Started { operation: FIRST_OPERATION }),
        (&[], CommandOutcome::Completed),
        (&[("remote", "gone")], CommandOutcome::Failed { message: "there is no remote gone".to_owned() }),
    ];

    for (arguments, expected) in cases {
        // Act
        let outcome = run(&context, FETCH, arguments);

        // Assert
        assert_eq!(outcome, expected, "case: {arguments:?}");
    }
    assert!(context.update(|app| CommandDispatcher::register_maybe_starting(app, fetch(), handler)).is_err(), "the id is taken");
}
