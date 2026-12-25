//! Integration tests for what the request of an agent leaves for the end of its update when it comes through a connection (MCPOPTIONS-055): all of it is
//! the agent's, however often work leaves work again, and the next update is nobody's.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc, thread};

use gpui::{App, AppContext as _, TestAppContext};
use rustide_automation::{AutomationClient as _, AutomationRequest, AutomationResponse, ChannelAutomationClient, RunOutcome, start_automation};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, CommandHandler, fixtures::with_mcp_on};

/// A command that agents may run. It leaves work for the end of the update that runs [`PROTECTED`] and leaves such work again, [`STEPS`] times.
const LEAVING: CommandId = CommandId::new("test.leaving");

/// A command for the user only.
const PROTECTED: CommandId = CommandId::new("test.protected");

/// A command that agents may run. It makes something, watches for its release and drops it.
const DROPPING: CommandId = CommandId::new("test.dropping");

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

/// Registers [`LEAVING`] and [`PROTECTED`], and returns who was behind each run of [`PROTECTED`].
fn register_commands(app: &mut App) -> Result<Rc<RefCell<Vec<CommandOrigin>>>, CommandError> {
    let runs: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
    let noted = Rc::clone(&runs);
    let leaving: CommandHandler = Rc::new(|_, handler_app| {
        leave_steps(handler_app, STEPS);
        Ok(())
    });
    let protected: CommandHandler = Rc::new(move |_, handler_app| {
        noted.borrow_mut().push(CommandDispatcher::origin(handler_app));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(LEAVING, "Leaving"), Some(leaving))?;
    let user_only = AgentAccess::UserOnly { reason: "Only the user can do this." };
    CommandDispatcher::register(app, Command::new(PROTECTED, "Protected").with_agent_access(user_only), Some(protected))?;
    Ok(runs)
}

/// Registers [`DROPPING`], and returns who was behind what ran when the thing that it dropped was released.
fn register_dropping(app: &mut App) -> Result<Rc<RefCell<Vec<CommandOrigin>>>, CommandError> {
    let releases: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
    let noted = Rc::clone(&releases);
    let dropping: CommandHandler = Rc::new(move |_, handler_app| {
        let noted = Rc::clone(&noted);
        let dropped = handler_app.new(|_| "something that the command drops");
        handler_app.observe_release(&dropped, move |_, release_app| noted.borrow_mut().push(CommandDispatcher::origin(release_app))).detach();
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(DROPPING, "Dropping"), Some(dropping))?;
    Ok(releases)
}

/// Registers [`DROPPING`], which here drops the last handle of something that is made now, in an update before the one of the request. Returns who was behind
/// what ran when that was released.
fn register_dropping_what_was_there(app: &mut App) -> Result<Rc<RefCell<Vec<CommandOrigin>>>, CommandError> {
    let releases: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
    let noted = Rc::clone(&releases);
    let kept = app.new(|_| "something that was there before the command");
    app.observe_release(&kept, move |_, release_app| noted.borrow_mut().push(CommandDispatcher::origin(release_app))).detach();
    let kept = RefCell::new(Some(kept));
    let dropping: CommandHandler = Rc::new(move |_, _| {
        drop(kept.take());
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(DROPPING, "Dropping"), Some(dropping))?;
    Ok(releases)
}

/// Lets `client` run [`LEAVING`] on another thread while `context` answers, and returns the outcome.
fn run_leaving_through(context: &TestAppContext, client: ChannelAutomationClient) -> Option<RunOutcome> {
    run_through(context, client, LEAVING)
}

/// Lets `client` run the command `id` on another thread while `context` answers, and returns the outcome.
fn run_through(context: &TestAppContext, client: ChannelAutomationClient, id: CommandId) -> Option<RunOutcome> {
    let (sender, receiver) = async_channel::bounded(1);
    context.executor().allow_parking();
    let worker = thread::spawn(move || {
        let request = AutomationRequest::RunCommand { command: id.as_str().to_owned(), arguments: BTreeMap::new() };
        let _sent = sender.send_blocking(client.send(request));
    });
    let response = context.foreground_executor().block_test(receiver.recv()).ok()?;
    worker.join().ok()?;
    match response {
        Ok(AutomationResponse::CommandRun { outcome }) => Some(outcome),
        _ => None,
    }
}

/// Covers MCPOPTIONS-055 and ADR 0006, points 5 and 7, at the place that answers agents: however often what the agent's command left leaves work again, a
/// command for the user only never runs in it.
#[test]
fn send_when_the_command_leaves_work_many_steps_deep_should_refuse_what_is_for_the_user_only_at_every_step() {
    // Arrange
    let context = TestAppContext::single();
    let runs = context.update(register_commands).expect("the ids are new");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();

    // Act
    let outcome = run_leaving_through(&context, client);

    // Assert
    assert!(matches!(outcome, Some(RunOutcome::Completed { .. })), "unexpected outcome: {outcome:?}");
    assert_eq!(*runs.borrow(), Vec::<CommandOrigin>::new(), "what is for the user only ran behind the agent's command");
}

/// Covers MCPOPTIONS-055 at the place that answers agents: what runs when something is released that the agent's command made and dropped is the agent's
/// too, although the command did not leave it as work.
#[test]
fn send_when_something_that_the_command_dropped_is_released_should_do_that_for_the_agent() {
    // Arrange
    let context = TestAppContext::single();
    let releases = context.update(register_dropping).expect("the id is new");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();

    // Act
    let outcome = run_through(&context, client, DROPPING);

    // Assert
    assert!(matches!(outcome, Some(RunOutcome::Completed { .. })), "unexpected outcome: {outcome:?}");
    assert!(matches!(releases.borrow().as_slice(), [CommandOrigin::Agent(Some(_))]), "who was behind the release: {:?}", releases.borrow());
}

/// Covers MCPOPTIONS-055 at the place that answers agents: what runs when something is released that was there before the agent's command, which dropped the
/// last handle of it, is the agent's too. gpui releases it before it comes to anything that the command left.
#[test]
fn send_when_the_command_drops_something_made_before_its_update_should_release_it_for_the_agent() {
    // Arrange
    let context = TestAppContext::single();
    let releases = context.update(register_dropping_what_was_there).expect("the id is new");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();

    // Act
    let outcome = run_through(&context, client, DROPPING);

    // Assert
    assert!(matches!(outcome, Some(RunOutcome::Completed { .. })), "unexpected outcome: {outcome:?}");
    assert!(matches!(releases.borrow().as_slice(), [CommandOrigin::Agent(Some(_))]), "who was behind the release: {:?}", releases.borrow());
}

/// Covers MCPOPTIONS-055 and ADR 0006, point 2: when the update of an agent's request has ended, nothing of the agent is left, so what a person's command
/// leaves in the next one runs for the user.
#[test]
fn send_when_the_request_has_been_answered_should_leave_the_next_update_to_the_user() {
    // Arrange
    let context = TestAppContext::single();
    let runs = context.update(register_commands).expect("the ids are new");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();

    // Act
    let outcome = run_leaving_through(&context, client);

    // Assert
    let by_a_person = context.update(|app| CommandDispatcher::run(LEAVING, &CommandArguments::default(), app));
    assert!(matches!(outcome, Some(RunOutcome::Completed { .. })), "unexpected outcome: {outcome:?}");
    assert_eq!((by_a_person, &*runs.borrow()), (CommandOutcome::Completed, &vec![CommandOrigin::User; STEPS]));
}
