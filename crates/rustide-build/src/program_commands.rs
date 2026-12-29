//! The commands about one of several debugged programs: choosing it, letting go of it and ending it (DEBUGRUN-163), and those that let go of all of them and
//! end all of them (DEBUGRUN-166).

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, DebugService, DebugServiceError, RegistrationError};

use crate::{
    build_menu::RUNS_PROGRAMS,
    session_commands::{ask_session, check_has_work},
    start_service::StartService,
};

/// Lets go of every debugged program, which run on by themselves (DEBUGRUN-166).
pub(crate) const DETACH_ALL: CommandId = CommandId::new("debug.detach-all");

/// Ends every debugged program (DEBUGRUN-166).
pub(crate) const TERMINATE_ALL: CommandId = CommandId::new("debug.terminate-all");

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

/// Adds Detach All and Terminate All to `app` (DEBUGRUN-166). They can run while there is a session; Detach All only once `starts` has started every program,
/// because the debugger cannot let go of one that it has not started.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_commands_for_all(app: &mut App, starts: &Entity<StartService>) -> Result<(), RegistrationError> {
    let detaching = Command::new(DETACH_ALL, "Detach All").with_icon("detach-all").with_agent_access(RUNS_PROGRAMS);
    CommandDispatcher::register(app, detaching, Some(Rc::new(|_, handler_app| ask_session(handler_app, DETACH_ALL, DebugService::detach_all))))?;
    let terminating = Command::new(TERMINATE_ALL, "Terminate All").with_agent_access(RUNS_PROGRAMS);
    CommandDispatcher::register(app, terminating, Some(Rc::new(|_, handler_app| ask_session(handler_app, TERMINATE_ALL, DebugService::terminate_all))))?;
    let of_enablement = starts.clone();
    let can_detach = move |enabled_app: &App| DebugService::phase(enabled_app).is_session() && !of_enablement.read(enabled_app).is_starting();
    CommandDispatcher::set_enablement(app, DETACH_ALL, Rc::new(can_detach));
    CommandDispatcher::set_enablement(app, TERMINATE_ALL, Rc::new(|enabled_app| DebugService::phase(enabled_app).is_session()));
    let of_check = starts.clone();
    let check_detaching = move |checked_app: &App| {
        check_has_work(checked_app, DETACH_ALL, DebugService::phase(checked_app).is_session())?;
        if of_check.read(checked_app).is_starting() {
            return Err("Detach All cannot run now: not every program has been started yet.".to_owned());
        }
        Ok(())
    };
    CommandDispatcher::set_run_check(app, DETACH_ALL, Rc::new(check_detaching));
    let check_terminating = |checked_app: &App| check_has_work(checked_app, TERMINATE_ALL, DebugService::phase(checked_app).is_session());
    CommandDispatcher::set_run_check(app, TERMINATE_ALL, Rc::new(check_terminating));
    Ok(())
}
