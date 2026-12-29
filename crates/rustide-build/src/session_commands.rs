//! The commands of a debugging session, and its controls on the toolbar (DEBUGRUN-010, DEBUGRUN-075, DEBUGRUN-124).

use std::{path::Path, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandId};
use rustide_user_interface::{
    CommandDispatcher, DebugPhase, DebugService, DebugServiceError, GroupPlace, NamedToolbar, RegistrationError, ToolbarButton, ToolbarGroup, ToolbarItem,
    register_named_toolbar, register_toolbar_group,
};
use rustide_workspace::DebugStepKind;

use crate::{
    debug_commands::{
        BREAK_ALL, CONTINUE, RESTART, SHOW_NEXT_STATEMENT, SHOW_THREADS_IN_SOURCE, START, STEP_INTO, STEP_OUT, STEP_OVER, STOP_DEBUGGING, break_all_command,
        continue_command, restart_command, start_command, step_into_command, step_out_command, step_over_command, stop_debugging_command,
    },
    program_commands::{register_commands_for_all, register_program_commands},
    session_boxes::BOXES_GROUP,
    start_service::{StartKind, StartService},
    thread_commands::register_thread_commands,
};

/// What a command asks of the debugging session.
type SessionRequest = fn(&mut DebugService, &mut Context<'_, DebugService>) -> Result<(), DebugServiceError>;

/// A control of a session on the toolbar: its command, its icon and its tooltip.
type SessionControl = (CommandId, &'static str, &'static str);

/// Says whether a command has something to do while the session is as far as given.
type PhaseCheck = fn(DebugPhase) -> bool;

/// The commands of a session, each with what says in which phases it has something to do. Without a session, the three that start one have something to do
/// only when the startup item can be started (DEBUGRUN-075). Stop Debugging is not among them: it has something to do before there is a session as well
/// (DEBUGRUN-085).
const PHASES: [(CommandId, PhaseCheck); 8] = [
    (START, starts_or_resumes),
    (CONTINUE, is_paused),
    (BREAK_ALL, is_running),
    (RESTART, has_program),
    (SHOW_NEXT_STATEMENT, is_paused),
    (STEP_INTO, starts_or_resumes),
    (STEP_OVER, starts_or_resumes),
    (STEP_OUT, is_paused),
];

/// The controls of a session on the toolbar, left to right, as the groups that separators stand between: each group with its identifier and its place, each
/// button with its command, its icon and its tooltip (DEBUGRUN-010).
const TOOLBAR_GROUPS: [(&str, u32, &[SessionControl]); 3] = [
    (
        "build.session",
        410,
        &[
            (BREAK_ALL, "break-all", "Break All (Ctrl+Alt+Break)"),
            (STOP_DEBUGGING, "stop-debugging", "Stop Debugging (Shift+F5)"),
            (RESTART, "restart-debugging", "Restart (Ctrl+Shift+F5)"),
        ],
    ),
    (
        "build.session-steps",
        420,
        &[
            (SHOW_NEXT_STATEMENT, "show-next-statement", "Show Next Statement (Alt+Num *)"),
            (STEP_INTO, "step-into", "Step Into (F11)"),
            (STEP_OVER, "step-over", "Step Over (F10)"),
            (STEP_OUT, "step-out", "Step Out (Shift+F11)"),
        ],
    ),
    ("build.session-threads", 430, &[(SHOW_THREADS_IN_SOURCE, "show-threads-in-source", "Show Threads in Source")]),
];

/// Shows and hides the toolbar with the controls of a session (MENUBAR-054).
const DEBUG_TOOLBAR: Command = Command::new(CommandId::new("view.toolbar-debug"), "Debug");

/// The groups of [`TOOLBAR_GROUPS`], and the boxes on the second row.
const DEBUG_TOOLBAR_GROUPS: &[&str] = &["build.session", "build.session-steps", "build.session-threads", BOXES_GROUP];

/// Returns whether the program is paused in `phase`.
const fn is_paused(phase: DebugPhase) -> bool {
    matches!(phase, DebugPhase::Paused)
}

/// Returns whether the program runs in `phase`.
const fn is_running(phase: DebugPhase) -> bool {
    matches!(phase, DebugPhase::Running)
}

/// Returns whether there is a program that runs or is paused in `phase`.
const fn has_program(phase: DebugPhase) -> bool {
    matches!(phase, DebugPhase::Running | DebugPhase::Paused)
}

/// Returns whether a command that starts a session, and lets the paused program of one go on, has something to do in `phase`.
const fn starts_or_resumes(phase: DebugPhase) -> bool {
    matches!(phase, DebugPhase::Stopped | DebugPhase::Paused)
}

/// Returns what Start is called in `phase` (DEBUGRUN-002, DEBUGRUN-075).
const fn start_label(phase: DebugPhase) -> &'static str {
    if is_paused(phase) { "Continue" } else { "Start" }
}

/// Returns how far the session is for Start and Continue: as if paused when any of its programs is, also while the current one runs (DEBUGRUN-165).
pub(crate) fn resuming_phase(app: &App) -> DebugPhase {
    if DebugService::can_resume(app) { DebugPhase::Paused } else { DebugService::phase(app) }
}

/// Returns what tells the command `id` how far the session is: [`resuming_phase`] for the two that let all paused programs go on, and that of the current
/// program for the others.
fn phase_reader(id: CommandId) -> fn(&App) -> DebugPhase {
    if id == START || id == CONTINUE { resuming_phase } else { DebugService::phase }
}

/// Asks the session for what the command `id` stands for.
///
/// # Errors
///
/// Returns, as a sentence, why the session did not take the request.
pub(crate) fn ask_session(app: &mut App, id: CommandId, ask: SessionRequest) -> Result<(), String> {
    let asked = DebugService::global(app).update(app, ask);
    asked.map_err(|error| format!("{} did nothing: {error}.", CommandDispatcher::label(app, id)))
}

/// Checks that the command `id` can run, for which `has_work` says whether it has something to do now.
///
/// # Errors
///
/// Returns a sentence that names the command and how far the session is (DEBUGRUN-075).
pub(crate) fn check_has_work(app: &App, id: CommandId, has_work: bool) -> Result<(), String> {
    if has_work {
        return Ok(());
    }
    let phase = DebugService::phase(app);
    Err(format!("{} cannot run now: the debugging session is {}.", CommandDispatcher::label(app, id), phase.name()))
}

/// Returns the buttons of a group of a session's controls: `buttons` while there is a session, none otherwise (DEBUGRUN-010).
fn toolbar_items(buttons: &[SessionControl], app: &App) -> Vec<ToolbarItem> {
    if !DebugService::phase(app).is_session() {
        return Vec::new();
    }
    buttons.iter().map(|(command, icon, tooltip)| ToolbarItem::Button(ToolbarButton::new(*command, icon, *tooltip).with_row_height())).collect()
}

/// Checks that there are controls of a session.
///
/// # Errors
///
/// Returns, as a sentence, that there is no session.
fn check_toolbar(app: &App) -> Result<(), String> {
    if DebugService::phase(app).is_session() { Ok(()) } else { Err("The toolbar Debug is there only while a program is debugged.".to_owned()) }
}

/// Adds the commands of a debugging session to `app`, which start the startup item through `starts` and ask the session's service for the rest, and the
/// session's controls on the toolbar (DEBUGRUN-010, DEBUGRUN-075), which make up the toolbar Debug (MENUBAR-054).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of the commands or of the toolbar groups is registered already.
pub(crate) fn register_session_commands(app: &mut App, starts: &Entity<StartService>) -> Result<(), RegistrationError> {
    let starting: [(Command, bool, SessionRequest); 3] = [
        (start_command(), false, DebugService::resume),
        (step_into_command(), true, |service, context| service.step(DebugStepKind::Into, context)),
        (step_over_command(), true, |service, context| service.step(DebugStepKind::Over, context)),
    ];
    for (command, should_stop_at_entry, ask) in starting {
        let (id, of_command) = (command.id, starts.clone());
        let phase_now = phase_reader(id);
        CommandDispatcher::register_maybe_starting(
            app,
            command,
            Rc::new(move |arguments, handler_app| {
                if let Some(project) = arguments.get("project") {
                    let kind = StartKind::WithDebugger { should_stop_at_entry };
                    return of_command.update(handler_app, |service, context| service.start_project(Path::new(project), kind, context)).map(Some);
                }
                if is_paused(phase_now(handler_app)) {
                    return ask_session(handler_app, id, ask).map(|()| None);
                }
                of_command.update(handler_app, |service, context| service.start(StartKind::WithDebugger { should_stop_at_entry }, context)).map(Some)
            }),
        )?;
    }
    register_asking_commands(app)?;
    let restarted = starts.clone();
    CommandDispatcher::register_starting(app, restart_command(), Rc::new(move |_, handler_app| restarted.update(handler_app, StartService::restart)))?;
    CommandDispatcher::set_label(app, START, Rc::new(|label_app| start_label(resuming_phase(label_app)).into()));
    follow_phases(app, starts);
    refuse_second_restart(app, starts);
    // In a session of several, there is something to pause as long as one of them runs (DEBUGRUN-154).
    CommandDispatcher::set_enablement(app, BREAK_ALL, Rc::new(DebugService::can_pause));
    CommandDispatcher::set_run_check(app, BREAK_ALL, Rc::new(|checked_app| check_has_work(checked_app, BREAK_ALL, DebugService::can_pause(checked_app))));
    register_program_commands(app)?;
    register_commands_for_all(app)?;
    register_thread_commands(app)?;
    CommandDispatcher::set_enablement(app, STOP_DEBUGGING, Rc::new(DebugService::can_stop));
    CommandDispatcher::set_run_check(
        app,
        STOP_DEBUGGING,
        Rc::new(|checked_app| check_has_work(checked_app, STOP_DEBUGGING, DebugService::can_stop(checked_app))),
    );
    for (id, place, buttons) in TOOLBAR_GROUPS {
        register_toolbar_group(
            app,
            ToolbarGroup { id, place: GroupPlace::new(place), items: Rc::new(move |drawn_app: &App| toolbar_items(buttons, drawn_app)) },
        )?;
    }
    register_named_toolbar(app, NamedToolbar { command: DEBUG_TOOLBAR, groups: DEBUG_TOOLBAR_GROUPS, presence: Some(Rc::new(check_toolbar)) })
}

/// Lets each command run only in the phases of a session in which it has work, or while `starts` can start one.
fn follow_phases(app: &mut App, starts: &Entity<StartService>) {
    for (id, has_work) in PHASES {
        let of_enablement = starts.clone();
        let phase_now = phase_reader(id);
        let is_enabled = move |enabled_app: &App| {
            let phase = phase_now(enabled_app);
            has_work(phase) && (phase.is_session() || of_enablement.read(enabled_app).can_start(enabled_app))
        };
        CommandDispatcher::set_enablement(app, id, Rc::new(is_enabled));
        let of_check = starts.clone();
        let check = move |checked_app: &App| {
            let phase = phase_now(checked_app);
            check_has_work(checked_app, id, has_work(phase))?;
            if phase.is_session() { Ok(()) } else { of_check.read(checked_app).check_startup(checked_app) }
        };
        CommandDispatcher::set_run_check(app, id, Rc::new(check));
    }
}

/// Adds the commands to `app` that only ask something of a session, and never start one.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
fn register_asking_commands(app: &mut App) -> Result<(), RegistrationError> {
    let asking: [(Command, SessionRequest); 4] = [
        (continue_command(), DebugService::resume),
        (stop_debugging_command(), DebugService::stop),
        (break_all_command(), DebugService::pause),
        (step_out_command(), |service, context| service.step(DebugStepKind::Out, context)),
    ];
    for (command, ask) in asking {
        let id = command.id;
        CommandDispatcher::register(app, command, Some(Rc::new(move |_, handler_app| ask_session(handler_app, id, ask))))?;
    }
    Ok(())
}

/// Lets Restart run only while there is a program and no start waits, so that pressed twice it starts once, and that it does not come between the starts of a
/// launch profile (DEBUGRUN-124, DEBUGRUN-160).
fn refuse_second_restart(app: &mut App, starts: &Entity<StartService>) {
    let (of_enablement, of_check) = (starts.clone(), starts.clone());
    let is_enabled = move |enabled_app: &App| has_program(DebugService::phase(enabled_app)) && !of_enablement.read(enabled_app).is_starting();
    CommandDispatcher::set_enablement(app, RESTART, Rc::new(is_enabled));
    CommandDispatcher::set_run_check(
        app,
        RESTART,
        Rc::new(move |checked_app| {
            check_has_work(checked_app, RESTART, has_program(DebugService::phase(checked_app)))?;
            if of_check.read(checked_app).is_restarting() {
                return Err("Restart cannot run now: it is already saving the files before it starts the program again.".to_owned());
            }
            if of_check.read(checked_app).is_starting() {
                return Err("Restart cannot run now: not every program has been started yet.".to_owned());
            }
            Ok(())
        }),
    );
}

#[cfg(test)]
#[path = "../tests/unit/session_commands.rs"]
mod tests;
