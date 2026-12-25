//! The commands of the dialog that offers unsaved work after a crash, and the state that shows the copies (RECOVER-047, RECOVER-061, RECOVER-062).

use std::rc::Rc;

use gpui::{App, Context};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{CommandDispatcher, CommandHandler, RecoveryService, StateRegistry};

/// File > Recover Unsaved Work...: offers all copies of unsaved changes that are left behind.
pub const RECOVER_UNSAVED_WORK: CommandId = CommandId::new("file.recover-unsaved-work");

/// Selects a row of the dialog.
pub(crate) const SELECT_COPY: CommandId = CommandId::new("recovery.select-copy");

/// Turns the tick of a row of the dialog around.
pub(crate) const TOGGLE_COPY: CommandId = CommandId::new("recovery.toggle-copy");

/// Turns the tick of the solution around.
pub(crate) const TOGGLE_SOLUTION: CommandId = CommandId::new("recovery.toggle-solution");

/// Opens what is ticked.
pub(crate) const RECOVER: CommandId = CommandId::new("recovery.recover");

/// Keeps the copies for some days without offering them again.
pub(crate) const DECLINE: CommandId = CommandId::new("recovery.decline");

/// Closes the dialog without deciding anything.
pub(crate) const CLOSE: CommandId = CommandId::new("recovery.close");

/// Why no agent can run any of these commands.
const USER_ONLY: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can decide about unsaved work from before a crash." };

/// The input of the commands for a row.
const ROW_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "row",
    description: "The number of the row, as the state files.unsaved-work shows it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Something that a command does with the service.
type ServiceChange = fn(&mut RecoveryService, &mut Context<'_, RecoveryService>) -> Result<(), String>;

/// Something that a command does with a row.
type RowChange = fn(&mut RecoveryService, usize, &mut Context<'_, RecoveryService>) -> Result<(), String>;

/// Registers the commands and the state `files.unsaved-work`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_recovery_commands(app: &mut App) -> Result<(), CommandError> {
    let whole: [(CommandId, &'static str, ServiceChange); 5] = [
        (RECOVER_UNSAVED_WORK, "Recover Unsaved Work...", RecoveryService::show),
        (TOGGLE_SOLUTION, "Open Solution with Recovered Files", RecoveryService::toggle_solution),
        (RECOVER, "Recover", RecoveryService::recover),
        (DECLINE, "Don't Recover", RecoveryService::decline),
        (CLOSE, "Close Recover Unsaved Work", RecoveryService::close),
    ];
    for (id, label, change) in whole {
        let handler: CommandHandler = Rc::new(move |_, handler_app| RecoveryService::change(handler_app, change));
        CommandDispatcher::register(app, Command::new(id, label).with_agent_access(USER_ONLY), Some(handler))?;
    }
    let rows: [(CommandId, &'static str, RowChange); 2] =
        [(SELECT_COPY, "Select File to Recover", RecoveryService::select), (TOGGLE_COPY, "Tick File to Recover", RecoveryService::toggle)];
    for (id, label, change) in rows {
        let handler: CommandHandler = Rc::new(move |arguments: &CommandArguments, handler_app| {
            let row = arguments.get("row").unwrap_or_default();
            let number = row.parse().map_err(|_| format!("{row} is not the number of a row."))?;
            RecoveryService::change(handler_app, |service, context| change(service, number, context))
        });
        let command = Command::new(id, label).with_parameters(ROW_PARAMETERS).with_agent_access(USER_ONLY);
        CommandDispatcher::register(app, command, Some(handler))?;
    }
    CommandDispatcher::set_visibility(app, RECOVER_UNSAVED_WORK, Rc::new(RecoveryService::has_copies));
    StateRegistry::register(
        app,
        "files.unsaved-work",
        "The copies of unsaved changes that a Rustide has left behind which did not end normally: the name, path, time and remark of each, whether it is ticked in the dialog that offers them and whether the user decided against it, but never its text. Copies of documents without a file are only counted for an AI agent. Also whether the dialog is open, the solution that it offers to open, and the columns of its list, left to right, with their widths in pixels: null for the one that takes the rest.",
        Rc::new(RecoveryService::state),
    )
    .map_err(|id| CommandError::DuplicateId { id: CommandId::new(id) })
}
