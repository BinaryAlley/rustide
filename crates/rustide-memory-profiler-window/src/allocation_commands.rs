//! The commands for the allocations of a session (MEMPROF-090 to MEMPROF-099, MEMPROF-140, MEMPROF-147).

use std::time::Duration;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter};
use rustide_heap_snapshot::{AllocationPart, AllocationSubject};
use rustide_user_interface::CommandDispatcher;
use rustide_workspace::{AllocationStretch, MemorySnapshotId};

use crate::{
    allocation_question::{AllocationQuestion, AllocationView, part_named, subject_of_row},
    graph_commands::time_argument,
    memory_analysis::MemoryAnalysis,
    memory_profiler_service::MemoryProfilerService,
    profiler_commands::{ACTS_ON_PROGRAMS, acting, argument, enable, parameter, register_reading},
};

/// Records the allocations of the program from now on.
pub(crate) const RECORD_ALLOCATIONS: CommandId = CommandId::new("memory-profiler.record-allocations");
/// Ends that.
pub(crate) const STOP_RECORDING_ALLOCATIONS: CommandId = CommandId::new("memory-profiler.stop-recording-allocations");
/// Shows what was allocated in a stretch of time.
pub(crate) const SHOW_ALLOCATIONS: CommandId = CommandId::new("memory-profiler.show-allocations");
/// Selects a stretch of time in the graph and asks what was allocated in it, or takes that back.
pub(crate) const SELECT_STRETCH: CommandId = CommandId::new("memory-profiler.select-stretch");
/// Asks something else about the same time.
pub(crate) const SHOW_ALLOCATIONS_BY: CommandId = CommandId::new("memory-profiler.show-allocations-by");
/// Takes a part out of the numbers, or puts it back.
pub(crate) const TOGGLE_ALLOCATION_PART: CommandId = CommandId::new("memory-profiler.toggle-allocation-part");
/// Selects a row of the list in view or of the one beside it.
pub(crate) const SELECT_ALLOCATION_ROW: CommandId = CommandId::new("memory-profiler.select-allocation-row");
/// Opens or closes a row of a tree of calls.
pub(crate) const TOGGLE_ALLOCATION_ROW: CommandId = CommandId::new("memory-profiler.toggle-allocation-row");
/// Shows the calls as bars, or as a tree again.
pub(crate) const TOGGLE_ALLOCATION_BARS: CommandId = CommandId::new("memory-profiler.toggle-allocation-bars");
/// Gives a call the whole width of the bars.
pub(crate) const SET_ALLOCATION_MIDDLE: CommandId = CommandId::new("memory-profiler.set-allocation-middle");
/// Shows no allocations any more, and cancels the work on them.
pub(crate) const CLOSE_ALLOCATIONS: CommandId = CommandId::new("memory-profiler.close-allocations");

/// The arguments that name a stretch of time.
const STRETCH_PARAMETERS: &[CommandParameter] = &[
    parameter("start", "Where the stretch begins, in milliseconds since the session began. It goes with end."),
    parameter("end", "Where it ends, in milliseconds since the session began."),
    parameter("snapshot", "In place of start and end, the number of a snapshot: the stretch is all of the session until that was taken."),
    parameter("before", "In place of these, the number of the snapshot at which the stretch begins. It goes with after."),
    parameter("after", "The number of the snapshot at which it ends."),
];

/// The arguments that name the stretch to select.
const SELECTED_PARAMETERS: &[CommandParameter] = &[
    parameter("start", "Where the stretch begins, in milliseconds since the session began. It goes with end; without both nothing is selected any more."),
    parameter("end", "Where it ends, in milliseconds since the session began."),
];

/// The arguments of a question.
const QUESTION_PARAMETERS: &[CommandParameter] = &[
    parameter(
        "view",
        "What is asked: types, methods, calls (from the start of each thread downwards), merged-calls (those of all threads together), callers (beginning with the methods that allocated), parts, or collected (what was allocated and collected between two compared snapshots). It has to be given.",
    ),
    parameter(
        "of",
        "The row, as the state memory-profiler.allocations has it, of the type, method, part or call that it is about. Without it, it is everything.",
    ),
    parameter("kind", "For parts, whether they are each a type, a namespace or an assembly. Without it, it is type."),
];

/// The argument that names a part.
const PART_PARAMETERS: &[CommandParameter] =
    &[parameter("row", "The row of the part, as the state memory-profiler.allocations has it in the view parts. It has to be given.")];

/// The arguments that name a row in view.
const NUMBER_PARAMETERS: &[CommandParameter] = &[
    parameter("number", "The place of the row in the rows of the state memory-profiler.allocations, counted from 0. It has to be given."),
    parameter("list", "main for the list in view, or beside for the one about its selected row, whose numbers the state has too. Without it, it is main."),
];

/// The argument that names the uppermost bar.
const MIDDLE_PARAMETERS: &[CommandParameter] =
    &[parameter("number", "The place of the row in the rows of the state memory-profiler.allocations, counted from 0. Without it, it is everything.")];

/// Registers the commands, which act on the document of `service` that was in front last.
///
/// # Errors
///
/// Returns a [`CommandError`] when one of them is registered already.
pub(crate) fn register_allocation_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let record = acting(service, |this, _, context| this.record_allocations(context));
    CommandDispatcher::register(app, Command::new(RECORD_ALLOCATIONS, "Record Allocations").with_agent_access(ACTS_ON_PROGRAMS), Some(record))?;
    enable(app, RECORD_ALLOCATIONS, service, MemoryAnalysis::check_can_record_allocations);
    let stop = acting(service, |this, _, context| this.stop_recording_allocations(context));
    let stopping = Command::new(STOP_RECORDING_ALLOCATIONS, "Stop Recording Allocations").with_agent_access(ACTS_ON_PROGRAMS);
    CommandDispatcher::register(app, stopping, Some(stop))?;
    enable(app, STOP_RECORDING_ALLOCATIONS, service, MemoryAnalysis::check_can_stop_recording);
    let show = acting(service, |this, arguments, context| this.show_allocations(stretch_argument(arguments)?, context));
    register_reading(app, Command::new(SHOW_ALLOCATIONS, "Show Allocations").with_parameters(STRETCH_PARAMETERS), show)?;
    enable(app, SHOW_ALLOCATIONS, service, MemoryAnalysis::check_session);
    let select = acting(service, |this, arguments, context| {
        let has_times = ["start", "end"].iter().any(|name| arguments.get(name).is_some());
        this.select_stretch(has_times.then(|| times_argument(arguments)).transpose()?, context)
    });
    register_reading(app, Command::new(SELECT_STRETCH, "Select Stretch of Time").with_parameters(SELECTED_PARAMETERS), select)?;
    enable(app, SELECT_STRETCH, service, MemoryAnalysis::check_session);
    let ask = acting(service, |this, arguments, context| this.show_allocations_by(question_argument(arguments)?, context));
    register_reading(app, Command::new(SHOW_ALLOCATIONS_BY, "Show Allocations By").with_parameters(QUESTION_PARAMETERS), ask)?;
    let toggle = acting(service, |this, arguments, context| this.toggle_allocation_part(row_argument(arguments, "row")?, context));
    register_reading(app, Command::new(TOGGLE_ALLOCATION_PART, "Take Part Out of Allocations").with_parameters(PART_PARAMETERS), toggle)?;
    register_row_commands(app, service)?;
    let close = acting(service, |this, _, context| this.close_allocations(context));
    register_reading(app, Command::new(CLOSE_ALLOCATIONS, "Close Allocations"), close)?;
    for id in [SHOW_ALLOCATIONS_BY, TOGGLE_ALLOCATION_PART, CLOSE_ALLOCATIONS] {
        enable(app, id, service, MemoryAnalysis::check_shows_allocations);
    }
    Ok(())
}

/// Registers the commands for the rows in view.
///
/// # Errors
///
/// Returns a [`CommandError`] when one of them is registered already.
fn register_row_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let select = acting(service, |this, arguments, context| {
        let (number, is_beside) = number_argument(arguments)?;
        this.select_allocation_row(number, is_beside, context)
    });
    register_reading(app, Command::new(SELECT_ALLOCATION_ROW, "Select Row of Allocations").with_parameters(NUMBER_PARAMETERS), select)?;
    let toggle = acting(service, |this, arguments, context| {
        let (number, is_beside) = number_argument(arguments)?;
        this.toggle_allocation_row(number, is_beside, context)
    });
    register_reading(app, Command::new(TOGGLE_ALLOCATION_ROW, "Open or Close Row of Allocations").with_parameters(NUMBER_PARAMETERS), toggle)?;
    let bars = acting(service, |this, _, context| this.toggle_allocation_bars(context));
    register_reading(app, Command::new(TOGGLE_ALLOCATION_BARS, "Show Calls as Bars"), bars)?;
    let middle = acting(service, |this, arguments, context| {
        let number = arguments.get("number").map(|_| number_argument(arguments).map(|(number, _)| number)).transpose()?;
        this.set_allocation_middle(number, context)
    });
    register_reading(app, Command::new(SET_ALLOCATION_MIDDLE, "Give Call the Whole Width").with_parameters(MIDDLE_PARAMETERS), middle)?;
    for id in [SELECT_ALLOCATION_ROW, TOGGLE_ALLOCATION_ROW, TOGGLE_ALLOCATION_BARS, SET_ALLOCATION_MIDDLE] {
        enable(app, id, service, MemoryAnalysis::check_shows_allocations);
    }
    Ok(())
}

/// Returns the number of the row that `arguments` name, and whether it is in the list beside.
///
/// # Errors
///
/// Returns that they name none.
fn number_argument(arguments: &CommandArguments) -> Result<(u32, bool), String> {
    let number = argument(arguments, "number")?.parse().map_err(|_| "number must be the place of a row, in digits.".to_owned())?;
    match arguments.get("list") {
        None | Some("main") => Ok((number, false)),
        Some("beside") => Ok((number, true)),
        Some(_) => Err("list must be main or beside.".to_owned()),
    }
}

/// Returns the stretch that `arguments` name.
///
/// # Errors
///
/// Returns that they name none, or more than one.
fn stretch_argument(arguments: &CommandArguments) -> Result<AllocationStretch, String> {
    let has = |names: &[&str]| names.iter().any(|name| arguments.get(name).is_some());
    match (has(&["start", "end"]), has(&["snapshot"]), has(&["before", "after"])) {
        (true, false, false) => times_argument(arguments).map(|(start, end)| AllocationStretch::Between(start, end)),
        (false, true, false) => Ok(AllocationStretch::UntilSnapshot(snapshot(arguments, "snapshot")?)),
        (false, false, true) => Ok(AllocationStretch::BetweenSnapshots(snapshot(arguments, "before")?, snapshot(arguments, "after")?)),
        (false, false, false) | (true, true, _) | (true, _, true) | (_, true, true) => {
            Err("Give either start and end, or snapshot, or before and after.".to_owned())
        }
    }
}

/// Returns the session times that the arguments `start` and `end` name.
///
/// # Errors
///
/// Returns that one of them is missing or no time, or that they are in the wrong order.
fn times_argument(arguments: &CommandArguments) -> Result<(Duration, Duration), String> {
    let time = |name| time_argument(arguments, name).map(|time| Duration::try_from_secs_f64(time.milliseconds() / 1_000.0).unwrap_or(Duration::MAX));
    let (start, end) = (time("start")?, time("end")?);
    if start < end { Ok((start, end)) } else { Err("start has to be before end.".to_owned()) }
}

/// Returns the snapshot that the argument `name` names.
///
/// # Errors
///
/// Returns that it is missing or no number.
fn snapshot(arguments: &CommandArguments, name: &str) -> Result<MemorySnapshotId, String> {
    argument(arguments, name)?.parse().map(MemorySnapshotId::new).map_err(|_| format!("{name} must be the number of a snapshot, in digits."))
}

/// Returns the question that `arguments` ask.
///
/// # Errors
///
/// Returns that one of them makes no sense.
fn question_argument(arguments: &CommandArguments) -> Result<AllocationQuestion, String> {
    let view = AllocationView::named(argument(arguments, "view")?).ok_or("view must be types, methods, calls, merged-calls, callers, parts or collected.")?;
    let of = arguments.get("of").map(|_| row_argument(arguments, "of")).transpose()?;
    let kind = arguments.get("kind").map(|kind| part_named(kind).ok_or("kind must be type, namespace or assembly.")).transpose()?;
    if kind.is_some() && view != AllocationView::Parts {
        return Err("kind goes only with the view parts.".to_owned());
    }
    Ok(AllocationQuestion { view, of, kind: kind.unwrap_or(AllocationPart::Type) })
}

/// Returns what the row is about that the argument `name` names.
///
/// # Errors
///
/// Returns that it is missing or names no row.
fn row_argument(arguments: &CommandArguments, name: &str) -> Result<AllocationSubject, String> {
    subject_of_row(argument(arguments, name)?).ok_or_else(|| "There is no such row.".to_owned())
}
