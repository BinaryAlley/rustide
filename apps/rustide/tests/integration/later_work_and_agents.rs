//! Integration tests for what an agent's command leaves for later in the [`rustide::Workbench`] (MCPOPTIONS-055), when the request is answered inside an
//! update of somebody else: all of it is the agent's, however often it leaves work again, and the next update is the user's.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use gpui::App;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, CommandHandler, FileAccess};

use crate::edit_shell::EditShell;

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

/// Returns the request of an agent to run [`LEAVING`].
fn run_leaving() -> AutomationRequest {
    AutomationRequest::RunCommand { command: LEAVING.as_str().to_owned(), arguments: BTreeMap::new() }
}

/// Covers MCPOPTIONS-055 and ADR 0006, point 7, with the whole workbench and its window: however often what the agent's command left leaves work again, a
/// command for the user only never runs in it.
#[test]
fn answer_request_when_the_command_leaves_work_many_steps_deep_should_refuse_what_is_for_the_user_only_at_every_step() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let runs = shell.context.update(register_commands).expect("the ids are new");

    // Act
    let response = shell.context.update(|app| answer_request(run_leaving(), app));
    shell.settle();

    // Assert
    assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "unexpected response: {response:?}");
    assert_eq!(*runs.borrow(), Vec::<CommandOrigin>::new(), "what is for the user only ran behind the agent's command");
}

/// Covers MCPOPTIONS-055 and ADR 0006, point 2, with the whole workbench and its window: when the update in which an agent's request was answered has
/// ended, nothing of the agent is left, so what a person's command leaves in the next one runs for the user.
#[test]
fn answer_request_when_its_update_has_ended_should_leave_the_next_update_to_the_user() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let runs = shell.context.update(register_commands).expect("the ids are new");

    // Act
    shell.context.update(|app| answer_request(run_leaving(), app));

    // Assert
    let afterwards = shell.context.read(|app| (CommandDispatcher::origin(app), FileAccess::now(app).is_unrestricted()));
    let by_a_person = shell.context.update(|app| CommandDispatcher::run(LEAVING, &CommandArguments::default(), app));
    assert_eq!(afterwards, (CommandOrigin::Rustide, true), "nobody is behind what happens after the update");
    assert_eq!((by_a_person, &*runs.borrow()), (CommandOutcome::Completed, &vec![CommandOrigin::User; STEPS]));
}
