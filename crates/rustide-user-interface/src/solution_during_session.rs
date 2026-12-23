//! Keeping the open solution while a program of it is being debugged (DEBUGRUN-080).

use std::rc::Rc;

use gpui::App;
use rustide_commands::CommandId;

use crate::{CommandDispatcher, DebugService, NEW_PROJECT, OPEN_PROJECT_SOLUTION, recent_solutions::OPEN_RECENT_SOLUTION};

/// The shell's commands that put another solution, or a folder, in the place of the open one, those that are not implemented yet included.
const REPLACING_COMMANDS: [CommandId; 6] = [
    NEW_PROJECT,
    OPEN_PROJECT_SOLUTION,
    OPEN_RECENT_SOLUTION,
    CommandId::new("file.open-folder"),
    CommandId::new("file.open-workspace"),
    CommandId::new("file.open-web-site"),
];

/// Makes the command `id`, which puts another solution in the place of the open one, wait for the end of a debugging session: it is not enabled while there is
/// one, and fails when it is run all the same, whoever runs it and with whatever arguments (DEBUGRUN-080). A feature that brings such a command calls this when
/// it registers it, and asks [`check_no_program_is_debugged`] again when it opens the solution later than the command ran.
///
/// It takes the place of the command's enablement and of its run check ([`CommandDispatcher::set_enablement`], [`CommandDispatcher::set_run_check`]), so a
/// command with others of its own asks [`check_no_program_is_debugged`] in them instead.
pub fn keep_solution_during_session(app: &mut App, id: CommandId) {
    CommandDispatcher::set_enablement(app, id, Rc::new(|enabled_app| check_no_program_is_debugged(enabled_app).is_ok()));
    CommandDispatcher::set_run_check(app, id, Rc::new(check_no_program_is_debugged));
}

/// Checks that no program is being debugged, so that another solution may take the place of the open one (DEBUGRUN-080).
///
/// # Errors
///
/// Returns a sentence that says that one is.
pub fn check_no_program_is_debugged(app: &App) -> Result<(), String> {
    if DebugService::phase(app).is_session() {
        return Err("A program is being debugged, so the open solution stays open until the debugging session has ended.".to_owned());
    }
    Ok(())
}

/// Makes every command of the shell that puts another solution in the place of the open one wait for the end of a debugging session.
pub(crate) fn keep_solution_from_shell_commands(app: &mut App) {
    for id in REPLACING_COMMANDS {
        keep_solution_during_session(app, id);
    }
}
