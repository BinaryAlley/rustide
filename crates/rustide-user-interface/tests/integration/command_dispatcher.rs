//! Integration tests for [`CommandDispatcher`] where a whole update is an agent's (MCPOPTIONS-055): whoever answers an agent runs the request with
//! [`CommandDispatcher::update_for`], and then everything that runs until that update has ended is the agent's, however often work leaves work again.

use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

use gpui::{App, AppContext as _, TestAppContext};
use rustide_commands::{AgentAccess, AgentConnectionId, Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, CommandHandler, FileAccess, StatusMessage};

/// An agent with a connection of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));

/// Another agent.
const OTHER_AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(8)));

/// A command that agents may run. It leaves work for the end of the update that runs [`PROTECTED`] and leaves such work again, [`STEPS`] times.
const LEAVING: CommandId = CommandId::new("test.leaving");

/// A command for the user only.
const PROTECTED: CommandId = CommandId::new("test.protected");

/// How often the work that [`LEAVING`] leaves leaves work again: far more often than work of several origins in one update is kept apart.
const STEPS: usize = CommandDispatcher::LATER_STEPS_KEPT_APART * 3;

/// Leaves work for the end of the update that runs [`PROTECTED`] and leaves such work again, until `steps` of them have run.
fn leave_steps(app: &mut App, steps: usize) {
    let Some(steps_left) = steps.checked_sub(1) else { return };
    app.defer(move |later_app| {
        CommandDispatcher::run(PROTECTED, &CommandArguments::default(), later_app);
        leave_steps(later_app, steps_left);
    });
}

/// Returns an application with [`LEAVING`] and [`PROTECTED`], and how often [`PROTECTED`] ran.
#[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
fn with_protected_behind_many_steps() -> (TestAppContext, Rc<RefCell<usize>>) {
    let context = TestAppContext::single();
    let run_count: Rc<RefCell<usize>> = Rc::default();
    let counted = Rc::clone(&run_count);
    context.update(|app| {
        StatusMessage::set(app, "untouched");
        let leaving: CommandHandler = Rc::new(|_, handler_app| {
            leave_steps(handler_app, STEPS);
            Ok(())
        });
        let protected: CommandHandler = Rc::new(move |_, _| {
            *counted.borrow_mut() += 1;
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(LEAVING, "Leaving"), Some(leaving)).expect("the id is new");
        let user_only = AgentAccess::UserOnly { reason: "Only the user can do this." };
        CommandDispatcher::register(app, Command::new(PROTECTED, "Protected").with_agent_access(user_only), Some(protected)).expect("the id is new");
    });
    (context, run_count)
}

/// Runs [`LEAVING`].
fn run_leaving(app: &mut App) -> CommandOutcome {
    CommandDispatcher::run(LEAVING, &CommandArguments::default(), app)
}

/// Covers MCPOPTIONS-055 and ADR 0006, point 7, where an agent's request is answered: however often what its command left leaves work again, a command for
/// the user only never runs in it.
#[test]
fn update_for_when_an_agents_command_leaves_work_many_steps_deep_should_refuse_what_is_for_the_user_only_at_every_step() {
    // Arrange
    let (context, run_count) = with_protected_behind_many_steps();
    let async_app = context.to_async();

    // Act
    let outcome = CommandDispatcher::update_for(&async_app, AGENT, run_leaving);

    // Assert
    assert_eq!(*run_count.borrow(), 0, "what is for the user only ran behind a command that ended with {outcome:?}");
    assert_eq!(context.read(StatusMessage::text).as_ref(), "untouched");
}

/// Covers MCPOPTIONS-055 and ADR 0006, point 2: when the update of an agent's request has ended, nothing of the agent is left, so the next update is the
/// user's again.
#[test]
fn update_for_when_the_update_has_ended_should_leave_the_next_update_to_the_user() {
    // Arrange
    let (context, run_count) = with_protected_behind_many_steps();
    let async_app = context.to_async();

    // Act
    CommandDispatcher::update_for(&async_app, AGENT, run_leaving);

    // Assert
    let afterwards = context.read(|app| (CommandDispatcher::origin(app), FileAccess::now(app).is_unrestricted()));
    assert_eq!(afterwards, (CommandOrigin::Rustide, true), "nobody is behind what happens after the update");
    let by_a_person = context.update(run_leaving);
    assert_eq!((by_a_person, *run_count.borrow()), (CommandOutcome::Completed, STEPS), "everything that a person's command left ran");
}

/// Covers MCPOPTIONS-055 where an agent's request is answered: what runs because the command dropped something is the agent's too, although nothing
/// queued it.
#[test]
fn update_for_when_something_that_the_agents_command_dropped_is_released_should_do_that_for_the_agent() {
    // Arrange
    let context = TestAppContext::single();
    let async_app = context.to_async();
    let seen: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
    let noted = Rc::clone(&seen);

    // Act
    CommandDispatcher::update_for(&async_app, AGENT, move |app| {
        let dropped = app.new(|_| "something that the work drops");
        app.observe_release(&dropped, move |_, release_app| noted.borrow_mut().push(CommandDispatcher::origin(release_app))).detach();
    });

    // Assert
    assert_eq!(*seen.borrow(), [AGENT]);
}

/// Covers MCPOPTIONS-055 with MCPOPTIONS-059 for work that another agent's work left in the update of an agent's request: it is that other agent's, and
/// the rest of the update is the first one's again.
#[test]
fn update_for_when_work_in_it_runs_for_another_agent_should_keep_what_that_work_left_the_other_agents() {
    // Arrange
    let context = TestAppContext::single();
    let async_app = context.to_async();
    let seen: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
    let note = |noted: &Rc<RefCell<Vec<CommandOrigin>>>| {
        let noted = Rc::clone(noted);
        move |later_app: &mut App| noted.borrow_mut().push(CommandDispatcher::origin(later_app))
    };

    // Act
    CommandDispatcher::update_for(&async_app, AGENT, |app| {
        CommandDispatcher::run_for(app, OTHER_AGENT, |other_app| other_app.defer(note(&seen)));
        app.defer(note(&seen));
    });

    // Assert
    assert_eq!(*seen.borrow(), [OTHER_AGENT, AGENT]);
}

/// Covers MCPOPTIONS-055 for somebody who is no agent: the work runs for that one in an update of its own, and what it leaves is nobody's in particular.
#[test]
fn update_for_when_it_is_the_users_work_should_run_it_for_the_user_and_leave_nobody_behind_what_it_left() {
    // Arrange
    let context = TestAppContext::single();
    let async_app = context.to_async();
    let seen: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
    let noted = Rc::clone(&seen);

    // Act
    let during = CommandDispatcher::update_for(&async_app, CommandOrigin::User, move |app| {
        app.defer(move |later_app| noted.borrow_mut().push(CommandDispatcher::origin(later_app)));
        CommandDispatcher::origin(app)
    });

    // Assert
    assert_eq!(during, CommandOrigin::User);
    assert_eq!(*seen.borrow(), [CommandOrigin::Rustide]);
}

/// Covers MCPOPTIONS-055 for a request that fails badly: nothing of the agent stays in force.
#[test]
fn update_for_when_the_work_panics_should_leave_nobody_in_force() {
    // Arrange
    let context = TestAppContext::single();
    let async_app = context.to_async();

    // Act
    let ended = catch_unwind(AssertUnwindSafe(|| CommandDispatcher::update_for(&async_app, AGENT, |_| panic!("the work of this test fails"))));

    // Assert
    assert!(ended.is_err());
    assert_eq!(context.read(CommandDispatcher::origin), CommandOrigin::Rustide);
}
