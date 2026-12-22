//! The commands of a debugging session (DEBUGRUN-075).

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandId};
use rustide_user_interface::{CommandDispatcher, DebugPhase, DebugService, DebugServiceError, RegistrationError};
use rustide_workspace::DebugStepKind;

use crate::{
    debug_commands::{
        BREAK_ALL, CONTINUE, START, STEP_INTO, STEP_OUT, STEP_OVER, STOP_DEBUGGING, break_all_command, continue_command, start_command, step_into_command,
        step_out_command, step_over_command, stop_debugging_command,
    },
    start_service::{StartKind, StartService},
};

/// What a command asks of the debugging session.
type SessionRequest = fn(&mut DebugService, &mut Context<'_, DebugService>) -> Result<(), DebugServiceError>;

/// Says whether a command has something to do while the session is as far as given.
type PhaseCheck = fn(DebugPhase) -> bool;

/// The commands of a session, each with what says in which phases it has something to do. Without a session, the two that start one have something to do
/// only when the startup item can be started (DEBUGRUN-075).
const PHASES: [(CommandId, PhaseCheck); 7] = [
    (START, starts_or_resumes),
    (CONTINUE, is_paused),
    (STOP_DEBUGGING, DebugPhase::is_session),
    (BREAK_ALL, is_running),
    (STEP_INTO, starts_or_resumes),
    (STEP_OVER, is_paused),
    (STEP_OUT, is_paused),
];

/// Returns whether the program is paused in `phase`.
const fn is_paused(phase: DebugPhase) -> bool {
    matches!(phase, DebugPhase::Paused)
}

/// Returns whether the program runs in `phase`.
const fn is_running(phase: DebugPhase) -> bool {
    matches!(phase, DebugPhase::Running)
}

/// Returns whether a command that starts a session, and lets the paused program of one go on, has something to do in `phase`.
const fn starts_or_resumes(phase: DebugPhase) -> bool {
    matches!(phase, DebugPhase::Stopped | DebugPhase::Paused)
}

/// Returns what Start is called in `phase` (DEBUGRUN-002, DEBUGRUN-075).
const fn start_label(phase: DebugPhase) -> &'static str {
    if is_paused(phase) { "Continue" } else { "Start" }
}

/// Asks the session for what the command `id` stands for.
///
/// # Errors
///
/// Returns, as a sentence, why the session did not take the request.
fn ask_session(app: &mut App, id: CommandId, ask: SessionRequest) -> Result<(), String> {
    let asked = DebugService::global(app).update(app, ask);
    asked.map_err(|error| format!("{} did nothing: {error}.", CommandDispatcher::label(app, id)))
}

/// Checks that the command `id` has something to do while the session is as far as it is.
///
/// # Errors
///
/// Returns a sentence that names the command and how far the session is (DEBUGRUN-075).
fn check_phase(app: &App, id: CommandId, has_work: PhaseCheck) -> Result<(), String> {
    let phase = DebugService::phase(app);
    if has_work(phase) {
        return Ok(());
    }
    Err(format!("{} cannot run now: the debugging session is {}.", CommandDispatcher::label(app, id), phase.name()))
}

/// Adds the commands of a debugging session to `app`, which start the startup item through `starts` and ask the session's service for the rest
/// (DEBUGRUN-075).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of the commands is registered already.
pub(crate) fn register_session_commands(app: &mut App, starts: &Entity<StartService>) -> Result<(), RegistrationError> {
    let starting: [(Command, bool, SessionRequest); 2] =
        [(start_command(), false, DebugService::resume), (step_into_command(), true, |service, context| service.step(DebugStepKind::Into, context))];
    for (command, should_stop_at_entry, ask) in starting {
        let (id, of_command) = (command.id, starts.clone());
        CommandDispatcher::register_maybe_starting(
            app,
            command,
            Rc::new(move |_, handler_app| {
                if is_paused(DebugService::phase(handler_app)) {
                    return ask_session(handler_app, id, ask).map(|()| None);
                }
                of_command.update(handler_app, |service, context| service.start(StartKind::WithDebugger { should_stop_at_entry }, context)).map(Some)
            }),
        )?;
    }
    let asking: [(Command, SessionRequest); 5] = [
        (continue_command(), DebugService::resume),
        (stop_debugging_command(), DebugService::stop),
        (break_all_command(), DebugService::pause),
        (step_over_command(), |service, context| service.step(DebugStepKind::Over, context)),
        (step_out_command(), |service, context| service.step(DebugStepKind::Out, context)),
    ];
    for (command, ask) in asking {
        let id = command.id;
        CommandDispatcher::register(app, command, Some(Rc::new(move |_, handler_app| ask_session(handler_app, id, ask))))?;
    }
    CommandDispatcher::set_label(app, START, Rc::new(|label_app| start_label(DebugService::phase(label_app)).into()));
    for (id, has_work) in PHASES {
        let of_enablement = starts.clone();
        let is_enabled = move |enabled_app: &App| {
            let phase = DebugService::phase(enabled_app);
            has_work(phase) && (phase.is_session() || of_enablement.read(enabled_app).can_start(enabled_app))
        };
        CommandDispatcher::set_enablement(app, id, Rc::new(is_enabled));
        CommandDispatcher::set_run_check(app, id, Rc::new(move |checked_app| check_phase(checked_app, id, has_work)));
    }
    Ok(())
}
