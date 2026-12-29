//! The commands of Snapshot on Condition (MEMPROF-026, MEMPROF-140, MEMPROF-147).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandId, CommandParameter};
use rustide_user_interface::{CommandDispatcher, CommandHandler};

use crate::{
    condition_dialog::open_condition_dialog,
    memory_analysis::MemoryAnalysis,
    memory_profiler_service::MemoryProfilerService,
    profiler_commands::{ACTS_ON_PROGRAMS, NOT_OPEN, acting, argument, enable, parameter},
};

/// Opens the dialog.
pub(crate) const SNAPSHOT_ON_CONDITION: CommandId = CommandId::new("memory-profiler.snapshot-on-condition");
/// Changes a row of the dialog.
pub(crate) const SET_CONDITION: CommandId = CommandId::new("memory-profiler.set-condition");
/// Closes the dialog.
pub(crate) const CANCEL_CONDITION: CommandId = CommandId::new("memory-profiler.cancel-condition");
/// Starts a condition.
pub(crate) const START_CONDITION: CommandId = CommandId::new("memory-profiler.start-condition");
/// Ends it.
pub(crate) const STOP_CONDITION: CommandId = CommandId::new("memory-profiler.stop-condition");

/// The arguments of [`START_CONDITION`]. Without any it is what the open dialog says.
const START_PARAMETERS: &[CommandParameter] = &[
    parameter("grown-megabytes", "By how many megabytes the memory has to grow since the last snapshot. Without any number it is what the open dialog says."),
    parameter("grown-percent", "By how many percent it has to grow."),
    parameter("passed-megabytes", "Which size in megabytes it has to pass."),
    parameter("minutes", "After how many minutes there is always a snapshot."),
    parameter("most", "How many snapshots are taken at most."),
];

/// The arguments of [`SET_CONDITION`].
const ROW_PARAMETERS: &[CommandParameter] = &[
    parameter("condition", "grown-megabytes, grown-percent, passed-megabytes, minutes or most. It has to be given."),
    parameter("text", "The number in its box."),
    parameter("wanted", "true to check its box, or false."),
];

/// Registers the commands, which act on the document of `service` that was in front last.
///
/// # Errors
///
/// Returns a [`CommandError`] when one of them is registered already.
pub(crate) fn register_condition_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let opened = service.clone();
    let open: CommandHandler = Rc::new(move |_, handler_app| {
        let analysis = opened.read(handler_app).current().cloned().ok_or(NOT_OPEN)?;
        open_condition_dialog(&analysis, handler_app)
    });
    let mut register = |command: Command, handler| CommandDispatcher::register(app, command.with_agent_access(ACTS_ON_PROGRAMS), Some(handler));
    register(Command::new(SNAPSHOT_ON_CONDITION, "Snapshot on Condition"), open)?;
    let set = acting(service, |this, arguments, context| {
        let is_wanted = arguments.get("wanted").map(|text| text.parse::<bool>().map_err(|_| "wanted must be true or false.".to_owned())).transpose()?;
        this.set_condition_row(argument(arguments, "condition")?, (arguments.get("text"), is_wanted), context)
    });
    register(Command::new(SET_CONDITION, "Set Snapshot Condition").with_parameters(ROW_PARAMETERS), set)?;
    register(Command::new(CANCEL_CONDITION, "Cancel Snapshot Condition"), acting(service, |this, _, context| this.cancel_condition(context)))?;
    let start = acting(service, |this, arguments, context| this.start_condition(arguments, context));
    register(Command::new(START_CONDITION, "Start Snapshot Condition").with_parameters(START_PARAMETERS), start)?;
    register(Command::new(STOP_CONDITION, "Stop Snapshot Condition"), acting(service, |this, _, context| this.stop_condition(context)))?;
    enable(app, SNAPSHOT_ON_CONDITION, service, MemoryAnalysis::check_can_start_condition);
    enable(app, START_CONDITION, service, MemoryAnalysis::check_can_start_condition);
    enable(app, SET_CONDITION, service, MemoryAnalysis::check_condition_form);
    enable(app, CANCEL_CONDITION, service, MemoryAnalysis::check_condition_form);
    enable(app, STOP_CONDITION, service, MemoryAnalysis::check_can_stop_condition);
    Ok(())
}
