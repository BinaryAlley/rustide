//! Behavior tests of MCPOPTIONS-055 through MCP: the whole update in which an agent's request is answered is the agent's, however often the work that its
//! command left leaves work again, and the next update is the user's.

use std::{cell::RefCell, rc::Rc};

use gpui::{App, AppContext as _};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, CommandHandler};
use serde_json::json;

use crate::undo_redo_over_mcp::Agent;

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
fn register_leaving(app: &mut App) -> Result<Rc<RefCell<Vec<CommandOrigin>>>, CommandError> {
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

/// Covers MCPOPTIONS-055 and ADR 0006, points 2, 5 and 7, through MCP (AGENTS.md rules 61 to 63): however often what the agent's command left leaves work
/// again, a command for the user only never runs in it, and what a person's command leaves in the next update runs for the user.
#[test]
fn serve_mcp_when_an_agents_command_leaves_work_many_steps_deep_should_refuse_what_is_for_the_user_only_at_every_step() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created once");
    let runs = agent.context.update(register_leaving).expect("the ids are new");

    // Act
    let (result, is_error) = agent.call("command_test_leaving", &json!({}));

    // Assert
    assert!(!is_error, "the agent's command itself is harmless: {result}");
    assert_eq!(*runs.borrow(), Vec::<CommandOrigin>::new(), "what is for the user only ran behind the agent's command");
    let by_a_person = agent.context.update(|app| CommandDispatcher::run(LEAVING, &CommandArguments::default(), app));
    assert_eq!((by_a_person, &*runs.borrow()), (CommandOutcome::Completed, &vec![CommandOrigin::User; STEPS]), "the next update is the user's");
}

/// Covers MCPOPTIONS-055 through MCP (AGENTS.md rules 61 to 63): the whole update of a request is the agent's, so what runs because its command dropped
/// something is the agent's too, although nothing queued it behind the command.
#[test]
fn serve_mcp_when_something_that_an_agents_command_dropped_is_released_should_do_that_for_the_agent() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created once");
    let releases = agent.context.update(register_dropping).expect("the id is new");

    // Act
    let (result, is_error) = agent.call("command_test_dropping", &json!({}));

    // Assert
    assert!(!is_error, "the agent's command itself is harmless: {result}");
    assert!(matches!(releases.borrow().as_slice(), [CommandOrigin::Agent(Some(_))]), "who was behind the release: {:?}", releases.borrow());
}
