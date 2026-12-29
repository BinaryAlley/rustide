//! The commands about one of several debugged programs: choosing it, letting go of it and ending it (DEBUGRUN-163).

use std::rc::Rc;

use gpui::{App, Context};
use rustide_commands::{Command, CommandArguments, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, DebugService, DebugServiceError, RegistrationError};

use crate::{build_menu::RUNS_PROGRAMS, session_commands::check_has_work};

/// Makes a debugged program the current one (DEBUGRUN-153).
const CHOOSE_PROGRAM: CommandId = CommandId::new("debug.choose-program");

/// Lets go of a debugged program, which runs on by itself (DEBUGRUN-161).
const DETACH_PROGRAM: CommandId = CommandId::new("debug.detach-program");

/// Ends a debugged program (DEBUGRUN-161).
const TERMINATE_PROGRAM: CommandId = CommandId::new("debug.terminate-program");

/// The parameter that names the program.
const PROCESS_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "processId",
    description: "The number of the program's process, as the state debug.programs lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// What a command asks of the debugging session for the program with the given process.
type ProgramRequest = fn(&mut DebugService, u32, &mut Context<'_, DebugService>) -> Result<(), DebugServiceError>;

/// Returns the number of the process that `arguments` name.
///
/// # Errors
///
/// Returns a sentence that says what is missing or wrong.
fn process_argument(arguments: &CommandArguments) -> Result<u32, String> {
    let text = arguments.get("processId").ok_or("processId is missing: the number of the process of a debugged program.")?;
    text.parse::<u32>().map_err(|_| format!("processId must be the number of a process, as the state debug.programs lists it, not \"{text}\"."))
}

/// Adds the commands to `app`. They can run while there is a session.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_program_commands(app: &mut App) -> Result<(), RegistrationError> {
    let commands: [(Command, ProgramRequest); 3] = [
        (Command::new(CHOOSE_PROGRAM, "Switch To Process"), DebugService::choose_program),
        (Command::new(DETACH_PROGRAM, "Detach Process").with_agent_access(RUNS_PROGRAMS), DebugService::detach_program),
        (Command::new(TERMINATE_PROGRAM, "Terminate Process").with_agent_access(RUNS_PROGRAMS), DebugService::terminate_program),
    ];
    for (command, ask) in commands {
        let id = command.id;
        let handler = move |arguments: &CommandArguments, handler_app: &mut App| {
            let process_id = process_argument(arguments)?;
            let asked = DebugService::global(handler_app).update(handler_app, |service, context| ask(service, process_id, context));
            asked.map_err(|error| format!("{} did nothing: {error}.", CommandDispatcher::label(handler_app, id)))
        };
        CommandDispatcher::register(app, command.with_parameters(PROCESS_PARAMETERS), Some(Rc::new(handler)))?;
        CommandDispatcher::set_enablement(app, id, Rc::new(|enabled_app| DebugService::phase(enabled_app).is_session()));
        CommandDispatcher::set_run_check(app, id, Rc::new(move |checked_app| check_has_work(checked_app, id, DebugService::phase(checked_app).is_session())));
    }
    Ok(())
}
