//! The commands for the trail, the views of its subjects and the tables in them (MEMPROF-060 to MEMPROF-083, MEMPROF-140).

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandId, CommandParameter};
use rustide_user_interface::{CommandDispatcher, share_argument};
use rustide_workspace::WantedSet;

use crate::{
    content_findings::ContentFinding,
    dominator_chart::ChartForm,
    memory_analysis::MemoryAnalysis,
    memory_profiler_service::MemoryProfilerService,
    profiler_commands::{READS_PROGRAMS, acting, argument, enable, parameter, register_reading, register_reading_contents},
    profiler_view::ProfilerView,
    row_filter::{KindMode, TypeKind},
    table_kind::TableKind,
    table_menu::TableMenu,
    trail::TrailDirection,
    type_groups::TypeGrouping,
};

/// Shows the view before the present one again (MEMPROF-060).
pub(crate) const BACK: CommandId = CommandId::new("memory-profiler.back");
/// Shows the view that Back left (MEMPROF-060).
pub(crate) const FORWARD: CommandId = CommandId::new("memory-profiler.forward");
/// Goes to a block of the trail (MEMPROF-060).
pub(crate) const OPEN_BLOCK: CommandId = CommandId::new("memory-profiler.open-block");
/// The view Overview (MEMPROF-065).
pub(crate) const SHOW_OVERVIEW: CommandId = CommandId::new("memory-profiler.show-overview");
/// The view Generations (MEMPROF-077).
pub(crate) const SHOW_GENERATIONS: CommandId = CommandId::new("memory-profiler.show-generations");
/// The view Refers To (MEMPROF-081).
pub(crate) const SHOW_REFERS_TO: CommandId = CommandId::new("memory-profiler.show-refers-to");
/// The view Referred To By (MEMPROF-082).
pub(crate) const SHOW_REFERRED_TO_BY: CommandId = CommandId::new("memory-profiler.show-referred-to-by");
/// The view Paths, one by one (MEMPROF-083).
pub(crate) const SHOW_PATHS: CommandId = CommandId::new("memory-profiler.show-paths");
/// The view Paths, merged (MEMPROF-083).
pub(crate) const SHOW_MERGED_PATHS: CommandId = CommandId::new("memory-profiler.show-merged-paths");
/// The next path to a root (MEMPROF-083).
pub(crate) const NEXT_PATH: CommandId = CommandId::new("memory-profiler.next-path");
/// The one before.
pub(crate) const PREVIOUS_PATH: CommandId = CommandId::new("memory-profiler.previous-path");
/// Open What It Retains (MEMPROF-063).
pub(crate) const OPEN_RETAINED: CommandId = CommandId::new("memory-profiler.open-retained");
/// Opens the objects in a part of the heap (MEMPROF-077).
pub(crate) const OPEN_GENERATION: CommandId = CommandId::new("memory-profiler.open-generation");
/// Opens or closes a row of a tree.
pub(crate) const TOGGLE_ROW: CommandId = CommandId::new("memory-profiler.toggle-row");
/// Groups the types (MEMPROF-061).
pub(crate) const GROUP_TYPES: CommandId = CommandId::new("memory-profiler.group-types");
/// Groups them by assembly, which is not built yet.
pub(crate) const GROUP_BY_ASSEMBLY: CommandId = CommandId::new("memory-profiler.group-by-assembly");
/// Groups them by interface, which is not built yet.
pub(crate) const GROUP_BY_INTERFACE: CommandId = CommandId::new("memory-profiler.group-by-interface");
/// Lists only a kind of types, or leaves it out (MEMPROF-062).
pub(crate) const FILTER_KIND: CommandId = CommandId::new("memory-profiler.filter-kind");
/// The same for value types, which is not built yet.
pub(crate) const FILTER_VALUE_TYPES: CommandId = CommandId::new("memory-profiler.filter-value-types");
/// The same for the types of the solution, which is not built yet.
pub(crate) const FILTER_SOLUTION_TYPES: CommandId = CommandId::new("memory-profiler.filter-solution-types");
/// Makes the filter of a table of objects a regular expression, or takes that back (MEMPROF-062).
pub(crate) const USE_EXPRESSIONS: CommandId = CommandId::new("memory-profiler.use-regular-expressions");
/// The icon of that command.
pub(crate) const EXPRESSIONS_ICON: &str = "use-regular-expressions";
/// Opens the menu with the groupings.
pub(crate) const OPEN_GROUPING_MENU: CommandId = CommandId::new("memory-profiler.open-grouping-menu");
/// Opens the menu with the kinds of types.
pub(crate) const OPEN_KINDS_MENU: CommandId = CommandId::new("memory-profiler.open-kinds-menu");
/// Opens the menu at Take Snapshot (MEMPROF-106).
pub(crate) const OPEN_TAKING_MENU: CommandId = CommandId::new("memory-profiler.open-taking-menu");
/// Closes the open menu.
pub(crate) const CLOSE_MENU: CommandId = CommandId::new("memory-profiler.close-menu");
/// Opens what only the queue of finalizers holds (MEMPROF-067).
pub(crate) const OPEN_WAITING_FOR_FINALIZER: CommandId = CommandId::new("memory-profiler.open-waiting-for-finalizer");
/// Opens the objects that cannot move (MEMPROF-068).
pub(crate) const OPEN_PINNED_OBJECTS: CommandId = CommandId::new("memory-profiler.open-pinned-objects");
/// Opens the objects that nothing holds (MEMPROF-105).
pub(crate) const OPEN_NOT_HELD: CommandId = CommandId::new("memory-profiler.open-not-held");
/// Opens the strings with equal texts, or one group of them (MEMPROF-067).
pub(crate) const OPEN_EQUAL_STRINGS: CommandId = CommandId::new("memory-profiler.open-equal-strings");
/// Opens the nearly empty arrays (MEMPROF-067).
pub(crate) const OPEN_EMPTY_ARRAYS: CommandId = CommandId::new("memory-profiler.open-nearly-empty-arrays");
/// Opens what only delegates hold (MEMPROF-067).
pub(crate) const OPEN_EVENT_HANDLERS: CommandId = CommandId::new("memory-profiler.open-event-handlers");
/// Copies a value of the open object, or its text when it is a string (MEMPROF-081).
pub(crate) const COPY_VALUE: CommandId = CommandId::new("memory-profiler.copy-value");
/// Shows more of the text of the open string (MEMPROF-084).
pub(crate) const SHOW_MORE_TEXT: CommandId = CommandId::new("memory-profiler.show-more-text");
/// The view Dominators (MEMPROF-070).
pub(crate) const SHOW_DOMINATORS: CommandId = CommandId::new("memory-profiler.show-dominators");
/// The view Similar Retention (MEMPROF-075).
pub(crate) const SHOW_SIMILAR_RETENTION: CommandId = CommandId::new("memory-profiler.show-similar-retention");
/// Draws the dominators as rings (MEMPROF-071).
pub(crate) const SHOW_RINGS: CommandId = CommandId::new("memory-profiler.show-rings");
/// Draws them as bars (MEMPROF-071).
pub(crate) const SHOW_BARS: CommandId = CommandId::new("memory-profiler.show-bars");
/// Makes a row of the dominators the middle of the chart (MEMPROF-072).
pub(crate) const SET_MIDDLE: CommandId = CommandId::new("memory-profiler.set-middle");
/// Goes one level back from the middle (MEMPROF-072).
pub(crate) const LEAVE_MIDDLE: CommandId = CommandId::new("memory-profiler.leave-middle");
/// Only This Path (MEMPROF-072).
pub(crate) const ONLY_THIS_PATH: CommandId = CommandId::new("memory-profiler.only-this-path");
/// Opens the objects that a row of the dominators puts together.
pub(crate) const OPEN_DOMINATORS: CommandId = CommandId::new("memory-profiler.open-dominators");
/// Opens a group of similar objects (MEMPROF-075).
pub(crate) const OPEN_SIMILAR: CommandId = CommandId::new("memory-profiler.open-similar");
/// Moves the border between the two sides of Dominators or of Similar Retention.
pub(crate) const MOVE_VIEW_SPLITTER: CommandId = CommandId::new("memory-profiler.move-view-splitter");
/// The findings that are not built yet, with their headings (MEMPROF-067).
pub(crate) const MISSING_FINDINGS: [(CommandId, &str); 1] = [(CommandId::new("memory-profiler.open-bindings"), "Bindings of WPF")];

/// The input of [`OPEN_EQUAL_STRINGS`].
const GROUP_PARAMETERS: &[CommandParameter] = &[parameter(
    "group",
    "The number of a group of strings with the same text, as the overview in the state debug.memory-profiler has it; 1 is the one that wastes the most. Without it, all strings that have an equal one are opened.",
)];

/// The input of [`COPY_VALUE`].
const VALUE_PARAMETERS: &[CommandParameter] = &[parameter(
    "row",
    "value- and the place, from 0 on, among the values that stand above what the object refers to: the fields of an object that are no references, or refer to a string or to nothing; or the fields of all elements of an array that are no references. Without it, the whole text of a string is copied.",
)];

/// The input of [`OPEN_BLOCK`].
const BLOCK_PARAMETERS: &[CommandParameter] =
    &[parameter("block", "The number of the block, as the trail in the state debug.memory-profiler has it. It has to be given.")];

/// The input of [`OPEN_RETAINED`].
const RETAINED_PARAMETERS: &[CommandParameter] = &[parameter(
    "row",
    "The name of a row with a type or an object, as the state memory-profiler.rows has it. Without it, it is what the present block of the trail has.",
)];

/// The input of the commands for one row.
const ROW_PARAMETERS: &[CommandParameter] =
    &[parameter("row", "The name of the row, as the state memory-profiler.rows has it. Without it, it is the selected one.")];

/// The input of [`SHOW_DOMINATORS`].
const DOMINATOR_PARAMETERS: &[CommandParameter] =
    &[parameter("row", "The name of a type, as type- and its number in the states of the overview. Its outermost row is selected then. It can be left out.")];

/// The input of [`MOVE_VIEW_SPLITTER`].
const SHARE_PARAMETERS: &[CommandParameter] =
    &[parameter("share", "The part of the width that the left side gets, between 0.05 and 0.95. It has to be given.")];

/// The input of [`GROUP_TYPES`].
const GROUPING_PARAMETERS: &[CommandParameter] = &[parameter("grouping", "plain-list for none, or namespace. It has to be given.")];

/// The inputs of [`FILTER_KIND`].
const KIND_PARAMETERS: &[CommandParameter] = &[
    parameter("kind", "arrays, generic, or with-finalizer for the types whose objects have a finalizer. It has to be given."),
    parameter("mode", "only to list nothing else, or without to leave them out. The same once more takes it back. It has to be given."),
];

/// Registers the commands, which act on `service`.
///
/// # Errors
///
/// Returns a [`CommandError`] when one of them is registered already.
pub(crate) fn register_view_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    register_trail(app, service)?;
    register_views(app, service)?;
    register_openings(app, service)?;
    register_values(app, service)?;
    register_rows(app, service)?;
    register_menus(app, service)?;
    register_retention(app, service)?;
    register_missing(app)
}

/// Registers the commands for the trail.
fn register_trail(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let back = acting(service, |this, _, context| this.step(TrailDirection::Back, context));
    register_reading(app, Command::new(BACK, "Back in Memory Profiler"), back)?;
    enable(app, BACK, service, |this| this.check_can_step(TrailDirection::Back));
    let forward = acting(service, |this, _, context| this.step(TrailDirection::Forward, context));
    register_reading(app, Command::new(FORWARD, "Forward in Memory Profiler"), forward)?;
    enable(app, FORWARD, service, |this| this.check_can_step(TrailDirection::Forward));
    let open = acting(service, |this, arguments, context| {
        let block = argument(arguments, "block")?.parse().map_err(|_| "block must be the number of a block, in digits.")?;
        this.open_block(block, context)
    });
    register_reading(app, Command::new(OPEN_BLOCK, "Go to Block of Trail in Memory Profiler").with_parameters(BLOCK_PARAMETERS), open)
}

/// Registers the commands that choose the view.
fn register_views(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let views = [
        (SHOW_OVERVIEW, "Show Overview of Memory Snapshot", ProfilerView::Overview),
        (SHOW_GENERATIONS, "Show Generations of Memory Snapshot", ProfilerView::Table(TableKind::Generations)),
        (SHOW_REFERS_TO, "Show What Object Refers To", ProfilerView::Table(TableKind::RefersTo)),
        (SHOW_REFERRED_TO_BY, "Show What Refers to Object", ProfilerView::Table(TableKind::ReferredToBy)),
        (SHOW_PATHS, "Show Paths from Object to Roots", ProfilerView::Table(TableKind::PathSteps)),
        (SHOW_MERGED_PATHS, "Show Merged Paths from Object to Roots", ProfilerView::Table(TableKind::MergedPaths)),
    ];
    for (id, label, view) in views {
        register_reading(app, Command::new(id, label), acting(service, move |this, _, context| this.show(view, context)))?;
    }
    enable(app, SHOW_OVERVIEW, service, |this| this.check_can_show(ProfilerView::Overview));
    enable(app, SHOW_GENERATIONS, service, |this| this.check_can_show(ProfilerView::Table(TableKind::Generations)));
    enable(app, SHOW_REFERS_TO, service, |this| this.check_can_show(ProfilerView::Table(TableKind::RefersTo)));
    enable(app, SHOW_REFERRED_TO_BY, service, |this| this.check_can_show(ProfilerView::Table(TableKind::ReferredToBy)));
    enable(app, SHOW_PATHS, service, |this| this.check_can_show(ProfilerView::Table(TableKind::PathSteps)));
    enable(app, SHOW_MERGED_PATHS, service, |this| this.check_can_show(ProfilerView::Table(TableKind::MergedPaths)));
    Ok(())
}

/// Registers the commands that open objects.
fn register_openings(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let retained = acting(service, |this, arguments, context| this.open_retained(arguments.get("row"), context));
    register_reading(app, Command::new(OPEN_RETAINED, "Open What It Retains").with_parameters(RETAINED_PARAMETERS), retained)?;
    let generation = acting(service, |this, arguments, context| this.open_generation(arguments.get("row"), context));
    register_reading(app, Command::new(OPEN_GENERATION, "Open Objects of Generation").with_parameters(ROW_PARAMETERS), generation)?;
    let waiting = acting(service, |this, _, context| this.open_found(WantedSet::WaitingForFinalizer, "Waiting for a finalizer", context));
    register_reading(app, Command::new(OPEN_WAITING_FOR_FINALIZER, "Open Objects Waiting for Finalizer"), waiting)?;
    let pinned = acting(service, |this, _, context| this.open_found(WantedSet::Pinned, "Pinned objects", context));
    register_reading(app, Command::new(OPEN_PINNED_OBJECTS, "Open Pinned Objects"), pinned)?;
    let not_held = acting(service, |this, _, context| this.open_found(WantedSet::NotHeld, "Objects that nothing holds", context));
    register_reading(app, Command::new(OPEN_NOT_HELD, "Open Objects That Nothing Holds"), not_held)?;
    let strings = acting(service, |this, arguments, context| {
        let group =
            arguments.get("group").map(|text| text.parse::<usize>().ok().and_then(|number| number.checked_sub(1)).ok_or("group must be a number from 1 on."));
        this.open_finding(ContentFinding::EqualStrings(group.transpose()?), context)
    });
    register_reading_contents(app, Command::new(OPEN_EQUAL_STRINGS, "Open Equal Strings").with_parameters(GROUP_PARAMETERS), strings)?;
    let arrays = acting(service, |this, _, context| this.open_finding(ContentFinding::EmptyArrays, context));
    register_reading_contents(app, Command::new(OPEN_EMPTY_ARRAYS, "Open Nearly Empty Arrays"), arrays)?;
    let handlers = acting(service, |this, _, context| this.open_finding(ContentFinding::EventHandlers, context));
    register_reading_contents(app, Command::new(OPEN_EVENT_HANDLERS, "Open Objects Held by Event Handlers"), handlers)
}

/// Registers the commands for the values of the open object, for which an agent needs the permission to read the memory of programs (MEMPROF-144).
fn register_values(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let copy = acting(service, |this, arguments, context| this.copy_value(arguments.get("row"), context));
    register_reading_contents(app, Command::new(COPY_VALUE, "Copy Value of Object").with_icon("copy").with_parameters(VALUE_PARAMETERS), copy)?;
    enable(app, COPY_VALUE, service, MemoryAnalysis::check_has_values);
    let more = acting(service, |this, _, context| this.show_more_text(context));
    register_reading_contents(app, Command::new(SHOW_MORE_TEXT, "Show More of Text"), more)?;
    enable(app, SHOW_MORE_TEXT, service, MemoryAnalysis::check_has_more_text);
    Ok(())
}

/// Registers the commands for the rows of trees and for the paths.
fn register_rows(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let toggle = acting(service, |this, arguments, context| this.toggle_row(arguments.get("row"), context));
    register_reading(app, Command::new(TOGGLE_ROW, "Open or Close Row in Memory Profiler").with_parameters(ROW_PARAMETERS), toggle)?;
    let next = acting(service, |this, _, context| this.move_path(true, context));
    register_reading(app, Command::new(NEXT_PATH, "Next Path to Root"), next)?;
    enable(app, NEXT_PATH, service, |this| {
        let is_there = this.path_place().is_some_and(|(place, count)| place.saturating_add(1) < count);
        if is_there { Ok(()) } else { Err("There is no next path.".to_owned()) }
    });
    let previous = acting(service, |this, _, context| this.move_path(false, context));
    register_reading(app, Command::new(PREVIOUS_PATH, "Previous Path to Root"), previous)?;
    enable(app, PREVIOUS_PATH, service, |this| {
        let is_there = this.path_place().is_some_and(|(place, _)| place > 0);
        if is_there { Ok(()) } else { Err("There is no previous path.".to_owned()) }
    });
    Ok(())
}

/// Registers the commands for Dominators and Similar Retention.
fn register_retention(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let show = acting(service, |this, arguments, context| this.show_dominators(arguments.get("row"), context));
    register_reading(app, Command::new(SHOW_DOMINATORS, "Show Dominators").with_parameters(DOMINATOR_PARAMETERS), show)?;
    enable(app, SHOW_DOMINATORS, service, |this| this.check_can_show(ProfilerView::Table(TableKind::Dominators)));
    let similar = acting(service, |this, _, context| this.show(ProfilerView::Table(TableKind::Similar), context));
    register_reading(app, Command::new(SHOW_SIMILAR_RETENTION, "Show Similar Retention"), similar)?;
    enable(app, SHOW_SIMILAR_RETENTION, service, |this| this.check_can_show(ProfilerView::Table(TableKind::Similar)));
    for (id, label, form) in [(SHOW_RINGS, "Show Dominators as Rings", ChartForm::Rings), (SHOW_BARS, "Show Dominators as Bars", ChartForm::Bars)] {
        let draw = acting(service, move |this, _, context| {
            this.set_chart_form(form, context);
            Ok(())
        });
        register_reading(app, Command::new(id, label), draw)?;
    }
    let middle = acting(service, |this, arguments, context| this.set_middle(arguments.get("row"), context));
    register_reading(app, Command::new(SET_MIDDLE, "Make It the Middle").with_parameters(ROW_PARAMETERS), middle)?;
    let leave = acting(service, |this, _, context| this.leave_middle(context));
    register_reading(app, Command::new(LEAVE_MIDDLE, "Middle One Level Back"), leave)?;
    enable(app, LEAVE_MIDDLE, service, MemoryAnalysis::check_can_leave_middle);
    let only = acting(service, |this, _, context| this.toggle_only_path(context));
    register_reading(app, Command::new(ONLY_THIS_PATH, "Only This Path"), only)?;
    let open = acting(service, |this, arguments, context| this.open_branch(arguments.get("row"), context));
    register_reading(app, Command::new(OPEN_DOMINATORS, "Open These Objects").with_parameters(ROW_PARAMETERS), open)?;
    let group = acting(service, |this, arguments, context| this.open_similar(arguments.get("row"), context));
    register_reading(app, Command::new(OPEN_SIMILAR, "Open Similar Objects").with_parameters(ROW_PARAMETERS), group)?;
    let divide = acting(service, |this, arguments, context| this.set_view_share(share_argument(arguments)?, context));
    register_reading(app, Command::new(MOVE_VIEW_SPLITTER, "Move Splitter of Memory Profiler View").with_parameters(SHARE_PARAMETERS), divide)
}

/// Registers the commands for the groups and the kinds of types, and the menus with them.
fn register_menus(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let group = acting(service, |this, arguments, context| {
        let grouping = TypeGrouping::from_name(argument(arguments, "grouping")?).ok_or("grouping must be plain-list or namespace.")?;
        this.group_types(grouping, context)
    });
    register_reading(app, Command::new(GROUP_TYPES, "Group Types in Memory Profiler").with_parameters(GROUPING_PARAMETERS), group)?;
    let filter = acting(service, |this, arguments, context| {
        let kind = TypeKind::from_name(argument(arguments, "kind")?).ok_or("kind must be arrays, generic or with-finalizer.")?;
        let mode = KindMode::from_name(argument(arguments, "mode")?).ok_or("mode must be only or without.")?;
        this.filter_kind(kind, mode, context)
    });
    register_reading(app, Command::new(FILTER_KIND, "Filter Kind of Types in Memory Profiler").with_parameters(KIND_PARAMETERS), filter)?;
    let expression = acting(service, |this, _, context| this.toggle_expression(context));
    register_reading(app, Command::new(USE_EXPRESSIONS, "Use Regular Expressions in Memory Profiler").with_icon(EXPRESSIONS_ICON), expression)?;
    enable(app, USE_EXPRESSIONS, service, MemoryAnalysis::check_can_use_expressions);
    let grouping = acting(service, |this, _, context| this.open_menu(Some(TableMenu::Grouping), context));
    register_reading(app, Command::new(OPEN_GROUPING_MENU, "Group Types By"), grouping)?;
    enable(app, OPEN_GROUPING_MENU, service, |this| this.check_can_open_menu(TableMenu::Grouping));
    let kinds = acting(service, |this, _, context| this.open_menu(Some(TableMenu::Kinds), context));
    register_reading(app, Command::new(OPEN_KINDS_MENU, "Choose Kinds of Types").with_icon("column-filter"), kinds)?;
    enable(app, OPEN_KINDS_MENU, service, |this| this.check_can_open_menu(TableMenu::Kinds));
    let taking = acting(service, |this, _, context| this.open_menu(Some(TableMenu::Taking), context));
    register_reading(app, Command::new(OPEN_TAKING_MENU, "Choose What Memory Snapshot Has"), taking)?;
    enable(app, OPEN_TAKING_MENU, service, |this| this.check_can_open_menu(TableMenu::Taking));
    let close = acting(service, |this, _, context| this.open_menu(None, context));
    register_reading(app, Command::new(CLOSE_MENU, "Close Menu of Memory Profiler"), close)
}

/// Registers what is not built yet, so that its controls are marked (AGENTS.md rule 30). All of it will show what is in a snapshot (MEMPROF-147).
fn register_missing(app: &mut App) -> Result<(), CommandError> {
    let commands = [
        (GROUP_BY_ASSEMBLY, "Assembly"),
        (GROUP_BY_INTERFACE, "Interface"),
        (FILTER_VALUE_TYPES, "Value Types"),
        (FILTER_SOLUTION_TYPES, "Types of the Solution"),
    ];
    for (id, label) in commands.into_iter().chain(MISSING_FINDINGS) {
        CommandDispatcher::register(app, Command::new(id, label).with_agent_access(READS_PROGRAMS), None)?;
    }
    Ok(())
}
