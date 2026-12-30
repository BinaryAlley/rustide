//! The commands for the snapshots of a session and for what the document shows of them (MEMPROF-030 to MEMPROF-042, MEMPROF-052 to MEMPROF-059, MEMPROF-140).

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, PermissionNeed};
use rustide_heap_snapshot::ObjectChange;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, DELETE_FILES, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService, READ_PROGRAM_OUTPUT,
    RegistrationError,
};
use rustide_workspace::MemorySnapshotId;

use crate::{
    comparison_side::{CHANGES, ComparisonSide},
    memory_analysis::{MemoryAnalysis, TakeSnapshot},
    memory_profiler_service::MemoryProfilerService,
    numbers::size_text,
    profiler_commands::{ACTS_ON_PROGRAMS, NOT_OPEN, acting, argument, check_current, enable, parameter, register_reading},
    profiler_view::ProfilerView,
    table_kind::TableKind,
    table_rows::RowKey,
    view_commands::register_view_commands,
};

/// The bar of the session: Take Snapshot (MEMPROF-032).
pub(crate) const TAKE_SNAPSHOT: CommandId = CommandId::new("memory-profiler.take-snapshot");
/// Takes a snapshot with the texts and values of the program, from a dump of it (MEMPROF-106).
pub(crate) const TAKE_SNAPSHOT_WITH_CONTENTS: CommandId = CommandId::new("memory-profiler.take-snapshot-with-contents");
/// The icon of Take Snapshot (MEMPROF-002).
pub(crate) const TAKE_SNAPSHOT_ICON: &str = "take-snapshot";
/// Ends the work on a snapshot (MEMPROF-035).
pub(crate) const CANCEL_SNAPSHOT: CommandId = CommandId::new("memory-profiler.cancel-snapshot");
/// Deletes a snapshot, after a question (MEMPROF-038).
pub(crate) const DELETE_SNAPSHOT: CommandId = CommandId::new("memory-profiler.delete-snapshot");
/// Works out the retained sizes although too little memory is free (MEMPROF-125).
pub(crate) const WORK_OUT_RETAINED_SIZES: CommandId = CommandId::new("memory-profiler.work-out-retained-sizes");
/// Lets the user change the name of a snapshot in its tile (MEMPROF-031).
pub(crate) const BEGIN_RENAME: CommandId = CommandId::new("memory-profiler.begin-rename");
/// Ends that without a change.
pub(crate) const CANCEL_RENAME: CommandId = CommandId::new("memory-profiler.cancel-rename");
/// Gives a snapshot another name (MEMPROF-031).
pub(crate) const RENAME_SNAPSHOT: CommandId = CommandId::new("memory-profiler.rename-snapshot");
/// Selects the tile of a snapshot (MEMPROF-049).
pub(crate) const SELECT_SNAPSHOT: CommandId = CommandId::new("memory-profiler.select-snapshot");
/// Checks the box of a snapshot for a comparison, or takes that back (MEMPROF-040).
pub(crate) const CHOOSE_SNAPSHOT: CommandId = CommandId::new("memory-profiler.choose-snapshot");
/// Compares the two chosen snapshots (MEMPROF-040).
pub(crate) const COMPARE: CommandId = CommandId::new("memory-profiler.compare");
/// Takes back which snapshots are chosen, and ends the comparison (MEMPROF-040).
pub(crate) const CLEAR_COMPARISON: CommandId = CommandId::new("memory-profiler.clear-comparison");
/// Shows a snapshot (MEMPROF-030).
pub(crate) const OPEN_SNAPSHOT: CommandId = CommandId::new("memory-profiler.open-snapshot");
/// Shows the objects of a type (MEMPROF-042, MEMPROF-052).
pub(crate) const OPEN_TYPE: CommandId = CommandId::new("memory-profiler.open-type");
/// Shows the objects of a comparison that have survived, are new or are dead (MEMPROF-043).
pub(crate) const OPEN_COMPARED: CommandId = CommandId::new("memory-profiler.open-compared");
/// Shows what holds an object (MEMPROF-055).
pub(crate) const OPEN_OBJECT: CommandId = CommandId::new("memory-profiler.open-object");
/// Goes to the declaration of a type or a method (MEMPROF-052, MEMPROF-093).
pub(crate) const GO_TO_SOURCE: CommandId = CommandId::new("memory-profiler.go-to-source");
/// The view Types.
pub(crate) const SHOW_TYPES: CommandId = CommandId::new("memory-profiler.show-types");
/// The view Objects.
pub(crate) const SHOW_OBJECTS: CommandId = CommandId::new("memory-profiler.show-objects");
/// The view Comparison.
pub(crate) const SHOW_COMPARISON: CommandId = CommandId::new("memory-profiler.show-comparison");
/// The view What Holds It (MEMPROF-056).
pub(crate) const SHOW_WHAT_HOLDS_IT: CommandId = CommandId::new("memory-profiler.show-what-holds-it");
/// Shows more objects of a long path in What Holds It.
pub(crate) const SHOW_LEFT_OUT: CommandId = CommandId::new("memory-profiler.show-left-out");

/// What an agent needs to delete a snapshot (MEMPROF-142).
const DELETES_SNAPSHOTS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DELETE_FILES)]);

/// Who may work out the retained sizes when too little memory is free for that.
const USES_SCARCE_MEMORY: AgentAccess =
    AgentAccess::UserOnly { reason: "Only the user can decide to work with less free memory than Rustide wants to leave to other programs." };

/// The answer that deletes the snapshot.
const DELETE: QuestionAnswer = QuestionAnswer { id: "delete", permissions: &[&DELETE_FILES], is_default: false, is_way_out: false };

/// The answer that keeps it.
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };

/// Whether a snapshot is deleted.
const DELETE_QUESTION: QuestionKind = QuestionKind {
    id: "memory-profiler.delete-snapshot",
    description: "Whether a snapshot of the Memory Profiler is deleted.",
    answers: &[DELETE, CANCEL],
    user_only: None,
};

/// The answer that opens surviving objects in the older snapshot. What is in snapshots is only for agents that may read it.
const IN_OLDER: QuestionAnswer = QuestionAnswer { id: "before", permissions: &[&READ_PROGRAM_OUTPUT], is_default: false, is_way_out: false };

/// The answer that opens them in the newer one.
const IN_NEWER: QuestionAnswer = QuestionAnswer { id: "after", permissions: &[&READ_PROGRAM_OUTPUT], is_default: true, is_way_out: false };

/// The answer that opens nothing.
const OPEN_NONE: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// In which snapshot objects are opened that both have (MEMPROF-043).
const SIDE_QUESTION: QuestionKind = QuestionKind {
    id: "memory-profiler.choose-compared-snapshot",
    description: "In which of two compared snapshots the surviving objects are opened.",
    answers: &[IN_OLDER, IN_NEWER, OPEN_NONE],
    user_only: None,
};

/// The value of the input of [`TAKE_SNAPSHOT`] for the program of the debugging session.
const DEBUGGED: &str = "debugged";

/// The input of [`TAKE_SNAPSHOT`] and [`TAKE_SNAPSHOT_WITH_CONTENTS`].
const PROGRAM_PARAMETERS: &[CommandParameter] = &[parameter(
    "program",
    "debugged for the program that is debugged, whose document then comes to the front. Without it, it is the program of the document that was in front last.",
)];

/// How the commands name a snapshot.
const SNAPSHOT: CommandParameter = parameter("snapshot", "The number of the snapshot, as the state debug.memory-profiler has it. It has to be given.");

/// The input of the commands for one snapshot.
const SNAPSHOT_PARAMETERS: &[CommandParameter] = &[SNAPSHOT];

/// The inputs of [`RENAME_SNAPSHOT`].
const NAME_PARAMETERS: &[CommandParameter] =
    &[SNAPSHOT, parameter("name", "The new name, one line of at most 200 characters. An empty one changes nothing. It has to be given.")];

/// The inputs of [`OPEN_TYPE`].
const TYPE_PARAMETERS: &[CommandParameter] = &[
    parameter("row", "The name of the row, as the state memory-profiler.rows has it. Without it, it is the selected row."),
    parameter("side", "In a comparison, before for the objects of the older snapshot, or after. Without it, it is after, unless there are none of the type."),
];

/// The inputs of [`OPEN_COMPARED`].
const COMPARED_PARAMETERS: &[CommandParameter] = &[
    parameter("set", "Which objects: surviving, new or dead. It has to be given."),
    parameter("row", "The name of the row, as the state memory-profiler.rows has it. Without it, it is the selected row."),
    parameter(
        "side",
        "For surviving objects, before to open them in the older snapshot, or after. Without it, Rustide asks. New ones are only after, dead ones only before.",
    ),
];

/// The input of [`GO_TO_SOURCE`].
const SOURCE_PARAMETERS: &[CommandParameter] = &[parameter(
    "row",
    "The name of the row in the table of types, as the state memory-profiler.rows has it, or while allocations are shown of a type or a method, as the state memory-profiler.allocations has it. Without it, it is the selected one.",
)];

/// The input of [`OPEN_OBJECT`].
const OBJECT_PARAMETERS: &[CommandParameter] =
    &[parameter("row", "The name of the row or box, as the state memory-profiler.rows has it. Without it, it is the selected one.")];

/// The input of [`SHOW_LEFT_OUT`].
const STRETCH_PARAMETERS: &[CommandParameter] =
    &[parameter("stretch", "The name of the stretch, as the state debug.memory-profiler has it: shared, or way-1 and so on. It has to be given.")];

/// Registers the commands, which act on `service`, and the question of one of them.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_snapshot_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), RegistrationError> {
    QuestionService::register(app, DELETE_QUESTION)?;
    QuestionService::register(app, SIDE_QUESTION)?;
    register_work(app, service)?;
    register_names(app, service)?;
    register_comparing(app, service)?;
    register_views(app, service)?;
    register_view_commands(app, service)?;
    Ok(())
}

/// Registers the commands that take, work on and delete snapshots.
fn register_work(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    register_taking(app, service, Command::new(TAKE_SNAPSHOT, "Take Memory Snapshot"), MemoryAnalysis::take_snapshot)?;
    let with_contents = Command::new(TAKE_SNAPSHOT_WITH_CONTENTS, "Take Memory Snapshot with Contents");
    register_taking(app, service, with_contents, MemoryAnalysis::take_snapshot_with_contents)?;
    let cancel = on_snapshot(service, MemoryAnalysis::cancel_snapshot);
    let canceling = Command::new(CANCEL_SNAPSHOT, "Cancel Memory Snapshot").with_icon("cancel-build").with_agent_access(ACTS_ON_PROGRAMS);
    CommandDispatcher::register(app, canceling.with_parameters(SNAPSHOT_PARAMETERS), Some(cancel))?;
    let retry = on_snapshot(service, MemoryAnalysis::work_out_retained_sizes);
    let retrying = Command::new(WORK_OUT_RETAINED_SIZES, "Work Out Retained Sizes").with_agent_access(USES_SCARCE_MEMORY);
    CommandDispatcher::register(app, retrying.with_parameters(SNAPSHOT_PARAMETERS), Some(retry))?;
    let deleted = service.clone();
    let delete: CommandHandler = Rc::new(move |arguments, handler_app| {
        let analysis = deleted.read(handler_app).current().cloned().ok_or(NOT_OPEN)?;
        ask_and_delete(&analysis, snapshot_argument(arguments)?, handler_app)
    });
    let deleting = Command::new(DELETE_SNAPSHOT, "Delete Memory Snapshot").with_icon("remove").with_agent_access(DELETES_SNAPSHOTS);
    CommandDispatcher::register(app, deleting.with_parameters(SNAPSHOT_PARAMETERS), Some(delete))
}

/// Registers `command`, which takes a snapshot by `work`, of the program of the document in front or of the one that is debugged.
fn register_taking(app: &mut App, service: &Entity<MemoryProfilerService>, command: Command, work: TakeSnapshot) -> Result<(), CommandError> {
    let id = command.id;
    let taken = service.clone();
    let take: CommandHandler = Rc::new(move |arguments, handler_app| match arguments.get("program") {
        None => {
            let analysis = taken.read(handler_app).current().cloned().ok_or(NOT_OPEN)?;
            analysis.update(handler_app, work)
        }
        Some(DEBUGGED) => taken.update(handler_app, |this, context| this.take_snapshot_of_debugged(work, context)),
        Some(_) => Err("program must be debugged, or left out.".to_owned()),
    });
    let taking = command.with_icon(TAKE_SNAPSHOT_ICON).with_agent_access(ACTS_ON_PROGRAMS);
    CommandDispatcher::register(app, taking.with_parameters(PROGRAM_PARAMETERS), Some(take))?;
    enable(app, id, service, MemoryAnalysis::check_can_take);
    // A run check does not know the arguments, so one of the two programs is enough for it. The handler looks at the right one.
    let checked = service.clone();
    let check = move |run_app: &App| {
        check_current(&checked, MemoryAnalysis::check_can_take, run_app)
            .or_else(|reason| checked.read(run_app).check_can_take_of_debugged(run_app).map_err(|_| reason))
    };
    CommandDispatcher::set_run_check(app, id, Rc::new(check));
    Ok(())
}

/// Registers the commands for the tiles of snapshots and the names in them.
fn register_names(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let select = on_snapshot(service, MemoryAnalysis::select_snapshot);
    register_reading(app, Command::new(SELECT_SNAPSHOT, "Select Memory Snapshot").with_parameters(SNAPSHOT_PARAMETERS), select)?;
    let begin = on_snapshot(service, MemoryAnalysis::begin_rename);
    let command = Command::new(BEGIN_RENAME, "Change Name of Memory Snapshot").with_icon("pencil").with_parameters(SNAPSHOT_PARAMETERS);
    register_reading(app, command, begin)?;
    let cancel = acting(service, |this, _, context| this.cancel_rename(context));
    register_reading(app, Command::new(CANCEL_RENAME, "Keep Name of Memory Snapshot"), cancel)?;
    let rename = acting(service, |this, arguments, context| this.rename_snapshot(snapshot_argument(arguments)?, argument(arguments, "name")?, context));
    register_reading(app, Command::new(RENAME_SNAPSHOT, "Rename Memory Snapshot").with_parameters(NAME_PARAMETERS), rename)
}

/// Registers the commands for comparing two snapshots.
fn register_comparing(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let choose = on_snapshot(service, MemoryAnalysis::choose_snapshot);
    let command = Command::new(CHOOSE_SNAPSHOT, "Choose Memory Snapshot to Compare").with_parameters(SNAPSHOT_PARAMETERS);
    register_reading(app, command, choose)?;
    let compare = acting(service, |this, _, context| this.compare(context));
    register_reading(app, Command::new(COMPARE, "Compare Memory Snapshots").with_icon("compare"), compare)?;
    enable(app, COMPARE, service, |this| this.check_can_compare().map(drop));
    let clear = acting(service, |this, _, context| this.clear_comparison(context));
    register_reading(app, Command::new(CLEAR_COMPARISON, "Clear Memory Snapshot Comparison").with_icon("close"), clear)?;
    enable(app, CLEAR_COMPARISON, service, MemoryAnalysis::check_can_clear);
    Ok(())
}

/// Registers the commands that open snapshots, types and objects and choose the view.
fn register_views(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let open = on_snapshot(service, MemoryAnalysis::open_snapshot);
    register_reading(app, Command::new(OPEN_SNAPSHOT, "Open Memory Snapshot").with_parameters(SNAPSHOT_PARAMETERS), open)?;
    let open_type = acting(service, |this, arguments, context| {
        let side = arguments.get("side").map(|name| ComparisonSide::from_name(name).ok_or("side must be before or after.")).transpose()?;
        this.open_type(arguments.get("row"), side, context)
    });
    register_reading(app, Command::new(OPEN_TYPE, "Open Objects of Type").with_parameters(TYPE_PARAMETERS), open_type)?;
    register_opening_compared(app, service)?;
    let views = [
        (SHOW_TYPES, "Show Types of Memory Snapshot", ProfilerView::Table(TableKind::Types)),
        (SHOW_OBJECTS, "Show Objects of Memory Snapshot", ProfilerView::Table(TableKind::Objects)),
        (SHOW_COMPARISON, "Show Comparison of Memory Snapshots", ProfilerView::Table(TableKind::Comparison)),
        (SHOW_WHAT_HOLDS_IT, "Show What Holds Object", ProfilerView::WhatHoldsIt),
    ];
    for (id, label, view) in views {
        register_reading(app, Command::new(id, label), acting(service, move |this, _, context| this.show(view, context)))?;
    }
    enable(app, SHOW_TYPES, service, |this| this.check_can_show(ProfilerView::Table(TableKind::Types)));
    enable(app, SHOW_OBJECTS, service, |this| this.check_can_show(ProfilerView::Table(TableKind::Objects)));
    enable(app, SHOW_COMPARISON, service, |this| this.check_can_show(ProfilerView::Table(TableKind::Comparison)));
    enable(app, SHOW_WHAT_HOLDS_IT, service, |this| this.check_can_show(ProfilerView::WhatHoldsIt));
    let open_object = acting(service, |this, arguments, context| this.open_object(arguments.get("row"), context));
    register_reading(app, Command::new(OPEN_OBJECT, "Open Object").with_parameters(OBJECT_PARAMETERS), open_object)?;
    let show_more = acting(service, |this, arguments, context| this.show_left_out(argument(arguments, "stretch")?, context));
    let showing = Command::new(SHOW_LEFT_OUT, "Show Objects Left Out of Path").with_parameters(STRETCH_PARAMETERS);
    register_reading(app, showing, show_more)?;
    let gone_to = service.clone();
    let go: CommandHandler =
        Rc::new(move |arguments, handler_app| gone_to.update(handler_app, |this, context| this.go_to_source(arguments.get("row"), context)));
    register_reading(app, Command::new(GO_TO_SOURCE, "Go to Source Code").with_parameters(SOURCE_PARAMETERS), go)?;
    // With an argument it needs no selected row, so that this is no run check.
    let selecting = service.clone();
    CommandDispatcher::set_enablement(app, GO_TO_SOURCE, Rc::new(move |enabled_app| selecting.read(enabled_app).can_go_to_source(enabled_app)));
    Ok(())
}

/// Registers the command that opens the objects behind a number of a comparison object by object.
fn register_opening_compared(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let opened = service.clone();
    let open: CommandHandler = Rc::new(move |arguments, handler_app| {
        let analysis = opened.read(handler_app).current().cloned().ok_or(NOT_OPEN)?;
        let set = argument(arguments, "set")?;
        let change = CHANGES.into_iter().find(|(name, _)| *name == set).map(|(_, change)| change).ok_or("set must be surviving, new or dead.")?;
        let side = arguments.get("side").map(|name| ComparisonSide::from_name(name).ok_or("side must be before or after.")).transpose()?;
        // The selection can be another one when the question is answered.
        let row = analysis.read(handler_app).compared_row(arguments.get("row"), change, handler_app)?;
        match side.or_else(|| ComparisonSide::only_one_with(change)) {
            Some(known) => analysis.update(handler_app, |this, context| this.open_compared((row, change), known, context)),
            None => ask_and_open(&analysis, (row, change), handler_app),
        }
    });
    register_reading(app, Command::new(OPEN_COMPARED, "Open Compared Objects").with_parameters(COMPARED_PARAMETERS), open)
}

/// Opens the objects of `row` that have become `change`, which both snapshots have, after the question in which of them (MEMPROF-043).
///
/// # Errors
///
/// Returns why nobody can be asked now.
fn ask_and_open(analysis: &Entity<MemoryAnalysis>, row: (RowKey, ObjectChange), app: &mut App) -> Result<(), String> {
    let question = Question {
        kind: SIDE_QUESTION.id,
        origin: CommandDispatcher::origin(app),
        title: "Open Surviving Objects".into(),
        text: "Both snapshots have these objects. What refers to them can be different in each. Which snapshot should they be opened in?".into(),
        items: Vec::new(),
        note: None,
        labels: vec![(IN_OLDER.id, "Older Snapshot".into()), (IN_NEWER.id, "Newer Snapshot".into()), (OPEN_NONE.id, "Cancel".into())],
    };
    let asked = analysis.clone();
    let asking = QuestionService::ask(app, question, move |answer, answer_app| {
        if let Some(side) = ComparisonSide::from_name(answer) {
            let outcome = asked.update(answer_app, |this, context| this.open_compared(row, side, context));
            tracing::debug!(?outcome, "surviving objects were to be opened");
        }
    });
    asking.map(drop).map_err(|error| error.to_string())
}

/// Returns a handler that does `work` on the snapshot that its argument names.
fn on_snapshot(
    service: &Entity<MemoryProfilerService>,
    work: fn(&mut MemoryAnalysis, MemorySnapshotId, &mut Context<'_, MemoryAnalysis>) -> Result<(), String>,
) -> CommandHandler {
    acting(service, move |this, arguments, context| work(this, snapshot_argument(arguments)?, context))
}

/// Returns the snapshot that `arguments` name.
///
/// # Errors
///
/// Returns that none is named, or not by a number.
pub(crate) fn snapshot_argument(arguments: &CommandArguments) -> Result<MemorySnapshotId, String> {
    let number = argument(arguments, "snapshot")?.parse().map_err(|_| "snapshot must be the number of a snapshot, in digits.")?;
    Ok(MemorySnapshotId::new(number))
}

/// Deletes the snapshot `id` of `analysis`, after a question when there is something in it that would be lost (MEMPROF-038). An agent that may not read what is
/// in snapshots gets the question without the name and the size (MEMPROF-143).
///
/// # Errors
///
/// Returns that there is no such snapshot, or why nobody can be asked now.
fn ask_and_delete(analysis: &Entity<MemoryAnalysis>, id: MemorySnapshotId, app: &mut App) -> Result<(), String> {
    let snapshot = analysis.read(app).snapshot(id)?;
    let Some(heap) = snapshot.heap() else { return analysis.update(app, |this, context| this.delete_snapshot(id, context)) };
    let size = format!("{} of objects", size_text(heap.total().bytes));
    let item = QuestionItem::new(snapshot.name().to_owned()).with_detail(size);
    let question = Question {
        kind: DELETE_QUESTION.id,
        origin: CommandDispatcher::origin(app),
        title: "Delete Snapshot".into(),
        text: "This snapshot will be deleted, and with it a comparison that uses it. This cannot be undone.".into(),
        items: vec![item.guarded(Some(&READ_PROGRAM_OUTPUT), "A memory snapshot")],
        note: None,
        labels: vec![(DELETE.id, "Delete".into()), (CANCEL.id, "Cancel".into())],
    };
    let asked = analysis.clone();
    let asking = QuestionService::ask(app, question, move |answer, answer_app| {
        if answer == DELETE.id {
            let outcome = asked.update(answer_app, |this, context| this.delete_snapshot(id, context));
            tracing::debug!(?outcome, "a memory snapshot was to be deleted");
        }
    });
    asking.map(drop).map_err(|error| error.to_string())
}
