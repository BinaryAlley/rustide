//! The commands that run the program to a place in the source (DEBUGRUN-120, DEBUGRUN-121, DEBUGRUN-123).
//!
//! They find the statement as the commands for breakpoints do, and set no breakpoint: the debugging session keeps the place until the program pauses.

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, PermissionNeed};
use rustide_user_interface::{
    CommandDispatcher, DebugPhase, DebugService, DocumentWell, PlaceStarter, RUN_PROGRAMS, RegistrationError, RunPlace, StatusMessage,
};

use crate::{
    breakpoint_target::{BreakpointTarget, PLACE_PARAMETERS},
    statement_search::{FoundStatement, find_statement},
};

/// Runs the program to a statement.
pub(crate) const RUN_TO_CURSOR: CommandId = CommandId::new("editor.run-to-cursor");

/// Runs the program to a statement past every breakpoint and every thrown exception.
const FORCE_RUN_TO_CURSOR: CommandId = CommandId::new("editor.force-run-to-cursor");

/// The key context of the text editor, in which the shortcuts of the commands work.
pub(crate) const EDITOR_KEY_CONTEXT: &str = "Editor";

/// What the commands need from an agent: they let a program run, whether they start it or let it go on (DEBUGRUN-123).
const RUNS_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// How far the debugging session is, with the number of the pause that the program is in, if it is in one.
type SessionMoment = (DebugPhase, Option<u64>);

/// Returns how far the debugging session is now.
fn moment_now(app: &mut App) -> SessionMoment {
    let debug = DebugService::global(app);
    (DebugService::phase(app), debug.read(app).paused_frames().map(|(pause, _)| pause))
}

/// Checks that the program can run to a place by the command `id`: it is paused, or the startup item can be started.
///
/// # Errors
///
/// Returns, as a sentence, how far the session is, or what keeps the startup item from being started.
fn check_can_run(app: &App, id: CommandId) -> Result<(), String> {
    let phase = DebugService::phase(app);
    match (phase, PlaceStarter::of(app)) {
        (DebugPhase::Paused, _) => Ok(()),
        (DebugPhase::Stopped, Some(starter)) => (starter.check)(app),
        (DebugPhase::Stopped, None) | (DebugPhase::Starting | DebugPhase::Running, _) => {
            Err(format!("{} cannot run now: the debugging session is {}.", CommandDispatcher::label(app, id), phase.name()))
        }
    }
}

/// Returns whether the commands can run at the caret of the active one of `documents`.
fn is_enabled(documents: &Entity<DocumentWell>, app: &App) -> bool {
    let can_run = match DebugService::phase(app) {
        DebugPhase::Paused => true,
        DebugPhase::Stopped => PlaceStarter::of(app).is_some_and(|starter| (starter.can_start)(app)),
        DebugPhase::Starting | DebugPhase::Running => false,
    };
    // In a document that is closed to an agent the command says so when it runs.
    can_run && !matches!(BreakpointTarget::at_caret(documents, app), Ok(None))
}

/// Finds the statement that `arguments` name, or the one at the caret of the active one of `documents`, in the background and runs the program to it by the
/// command `id`.
///
/// # Errors
///
/// Returns why there is no such line, or that nothing knows the statements of the file.
fn run_to_place(id: CommandId, arguments: &CommandArguments, documents: &Entity<DocumentWell>, app: &mut App) -> Result<(), String> {
    let target = BreakpointTarget::of(arguments, documents, app)?;
    let asked_at = moment_now(app);
    find_statement(target, documents, app, move |found, found_app| {
        if let Err(message) = run_to_found(id, found, asked_at, found_app) {
            StatusMessage::set(found_app, message);
        }
    })
}

/// Runs the program to `found` by the command `id`, which was run when the session was as far as `asked_at` says.
///
/// # Errors
///
/// Returns, as a sentence, why the program does not run: the session has moved on, or the program cannot be started or go on.
fn run_to_found(id: CommandId, found: FoundStatement, asked_at: SessionMoment, app: &mut App) -> Result<(), String> {
    let label = CommandDispatcher::label(app, id);
    if moment_now(app) != asked_at {
        return Err(format!("{label} did nothing, because the debugging session has gone on meanwhile."));
    }
    check_can_run(app, id)?;
    let place = RunPlace { path: found.path, start: found.statement.start, is_forced: id == FORCE_RUN_TO_CURSOR };
    if asked_at.0 == DebugPhase::Paused {
        let asked = DebugService::global(app).update(app, |service, context| service.run_to(&place, context));
        return asked.map_err(|error| format!("{label} did nothing: {error}."));
    }
    let starter = PlaceStarter::of(app).ok_or_else(|| format!("{label} did nothing: no program can be started."))?;
    (starter.start)(place, app).map(drop)
}

/// Registers the commands that run the program to a place, which without arguments act at the caret of the active one of `documents`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one is registered already.
pub(crate) fn register_run_to_place(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), RegistrationError> {
    let commands = [Command::new(RUN_TO_CURSOR, "Run To Cursor").with_shortcut("Ctrl+F10"), Command::new(FORCE_RUN_TO_CURSOR, "Force Run To Cursor")];
    for command in commands {
        let id = command.id;
        let (acted_on, shown) = (documents.clone(), documents.clone());
        let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| run_to_place(id, arguments, &acted_on, run_app));
        let registered = command.with_shortcut_context(EDITOR_KEY_CONTEXT).with_parameters(PLACE_PARAMETERS).with_agent_access(RUNS_PROGRAMS);
        CommandDispatcher::register(app, registered, Some(handler))?;
        CommandDispatcher::set_enablement(app, id, Rc::new(move |asked_app| is_enabled(&shown, asked_app)));
        CommandDispatcher::set_run_check(app, id, Rc::new(move |checked_app| check_can_run(checked_app, id)));
    }
    Ok(())
}
