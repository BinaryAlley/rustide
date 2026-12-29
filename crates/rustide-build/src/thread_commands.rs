//! The commands about the threads of the paused program: choosing one, and those of the three buttons beside the box Thread, which do nothing yet
//! (DEBUGRUN-168).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{Command, CommandArguments, CommandId, CommandParameter, ParameterKind};
use rustide_debug_adapter::DebuggedThreadId;
use rustide_user_interface::{CommandDispatcher, DebugPhase, DebugService, RegistrationError, ToolbarButton, ToolbarItem};

use crate::session_commands::check_has_work;

/// Makes a thread the current one until the program runs on.
pub(crate) const CHOOSE_THREAD: CommandId = CommandId::new("debug.choose-thread");

/// Flags the current thread. It does nothing yet.
const FLAG_THREAD: CommandId = CommandId::new("debug.flag-current-thread");

/// Shows only the threads that are flagged. It does nothing yet.
const FLAGGED_THREADS: CommandId = CommandId::new("debug.show-flagged-threads");

/// Shows only the threads of the current program. It does nothing yet.
const THREADS_OF_PROGRAM: CommandId = CommandId::new("debug.show-threads-of-program");

/// The buttons beside the box Thread, from left to right: each with its command, its icon and its label, which is its tip too. Their shortcuts are named once
/// they do something.
const BUTTONS: [(CommandId, &str, &str); 3] = [
    (FLAG_THREAD, "flag-thread", "Flag Current Thread"),
    (FLAGGED_THREADS, "flagged-threads", "Show Only Flagged Threads"),
    (THREADS_OF_PROGRAM, "threads-of-program", "Show Only Threads of the Current Program"),
];

/// The parameter that names the thread.
const THREAD_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "thread",
    description: "The number of the thread, as the state debug.threads lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Returns the thread that `arguments` name.
///
/// # Errors
///
/// Returns a sentence that says what is missing or wrong.
fn thread_argument(arguments: &CommandArguments) -> Result<DebuggedThreadId, String> {
    let text = arguments.get("thread").ok_or("thread is missing: the number of a thread of the paused program.")?;
    let number = text.parse::<i64>();
    number.map(DebuggedThreadId::new).map_err(|_| format!("thread must be the number of a thread, as the state debug.threads lists it, not \"{text}\"."))
}

/// Returns whether the current program is paused, so that it has threads to choose from.
fn is_paused(app: &App) -> bool {
    matches!(DebugService::phase(app), DebugPhase::Paused)
}

/// Adds the commands to `app`. Choosing a thread can run while the program is paused.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_thread_commands(app: &mut App) -> Result<(), RegistrationError> {
    let choose = |arguments: &CommandArguments, handler_app: &mut App| {
        let thread_id = thread_argument(arguments)?;
        let chosen = DebugService::global(handler_app).update(handler_app, |service, context| service.choose_thread(thread_id, context));
        chosen.map_err(|error| format!("{} did nothing: {error}.", CommandDispatcher::label(handler_app, CHOOSE_THREAD)))
    };
    CommandDispatcher::register(app, Command::new(CHOOSE_THREAD, "Switch To Thread").with_parameters(THREAD_PARAMETERS), Some(Rc::new(choose)))?;
    CommandDispatcher::set_enablement(app, CHOOSE_THREAD, Rc::new(is_paused));
    CommandDispatcher::set_run_check(app, CHOOSE_THREAD, Rc::new(|checked_app| check_has_work(checked_app, CHOOSE_THREAD, is_paused(checked_app))));
    for (id, icon, label) in BUTTONS {
        CommandDispatcher::register(app, Command::new(id, label).with_icon(icon).not_implemented(), None)?;
    }
    Ok(())
}

/// Returns the three buttons beside the box Thread.
pub(crate) fn thread_buttons() -> impl Iterator<Item = ToolbarItem> {
    BUTTONS.into_iter().map(|(command, icon, label)| ToolbarItem::Button(ToolbarButton::new(command, icon, label).with_row_height()))
}
