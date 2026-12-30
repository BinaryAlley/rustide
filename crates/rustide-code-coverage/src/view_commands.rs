//! The commands of the window "Code Coverage" (COVERAGE-052 to COVERAGE-056, COVERAGE-070, COVERAGE-080, COVERAGE-122). All of them work without a window. A
//! command that misses an argument refuses with its own message.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{
    ColumnSorting, CommandDispatcher, CommandHandler, DocumentWell, SelectionChange, SortDirection, open_source, register_column_commands,
};

use crate::{
    coverage_columns::{ARRANGED_COLUMNS, COLUMNS},
    coverage_settings::hotspot_limits,
    coverage_view::CoverageView,
    result_files::{ResultFile, ResultFiles},
    risk_hotspots::HotspotCount,
    shown_view::ShownView,
    table_choices::{CoverageGrouping, GroupName},
};

/// Chooses a view.
pub(crate) const SET_VIEW: CommandId = CommandId::new("code-coverage.set-view");
/// Chooses the grouping.
pub(crate) const GROUP_BY: CommandId = CommandId::new("code-coverage.group-by");
/// Lists only the classes with a text in their names.
pub(crate) const FILTER: CommandId = CommandId::new("code-coverage.filter");
/// Sorts the table.
pub(crate) const SORT: CommandId = CommandId::new("code-coverage.sort");
/// Folds all groups.
pub(crate) const COLLAPSE_ALL: CommandId = CommandId::new("code-coverage.collapse-all");
/// Unfolds all groups.
pub(crate) const EXPAND_ALL: CommandId = CommandId::new("code-coverage.expand-all");
/// Goes to a class.
pub(crate) const OPEN_CLASS: CommandId = CommandId::new("code-coverage.open-class");
/// Goes to a method.
pub(crate) const OPEN_METHOD: CommandId = CommandId::new("code-coverage.open-method");
/// Selects a row of the table.
pub(crate) const SELECT_ROW: CommandId = CommandId::new("code-coverage.select-row");
/// Folds or unfolds a group.
pub(crate) const TOGGLE_GROUP: CommandId = CommandId::new("code-coverage.toggle-group");
/// Selects a hotspot.
pub(crate) const SELECT_HOTSPOT: CommandId = CommandId::new("code-coverage.select-hotspot");
/// Chooses the assembly whose hotspots are listed.
pub(crate) const CHOOSE_ASSEMBLY: CommandId = CommandId::new("code-coverage.choose-hotspots-assembly");
/// Chooses how many hotspots are listed.
pub(crate) const SET_COUNT: CommandId = CommandId::new("code-coverage.set-hotspots-count");
/// Lists only the hotspots with a text in their names.
pub(crate) const FILTER_HOTSPOTS: CommandId = CommandId::new("code-coverage.filter-hotspots");
/// Opens all results as a file.
pub(crate) const OPEN_RESULTS_FILE: CommandId = CommandId::new("code-coverage.open-results-file");
/// Opens the hotspots as a file.
pub(crate) const OPEN_HOTSPOTS_FILE: CommandId = CommandId::new("code-coverage.open-risk-hotspots-file");

/// The parameter `name`, which is `description`.
const fn parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// What becomes of the other rows when one is selected.
const SELECTION: CommandParameter = parameter(
    "selection",
    "What becomes of the other rows: only unselects them, toggle keeps them and turns the row itself around, range selects from the row selected last in another way up to this one. It is only when left out.",
);

/// The assembly of a class or method.
const ASSEMBLY: CommandParameter = parameter("assembly", "The name of the assembly, as the states of code coverage write it. It has to be given.");

/// A class.
const CLASS: CommandParameter = parameter("class", "The name of the class, as the states of code coverage write it. It has to be given.");

/// A method.
const METHOD: CommandParameter = parameter("method", "The method, as the state code-coverage.risk-hotspots writes it. It has to be given.");

/// The assembly of a group.
const GROUP_ASSEMBLY: CommandParameter = parameter("assembly", "The assembly of the group. It is left out for the one group that has everything.");

/// The namespace of a group.
const GROUP_NAMESPACE: CommandParameter =
    parameter("namespace", "The namespace of the group, as the state code-coverage.window writes it. It is left out for the group of a whole assembly.");

/// The class of a row.
const ROW_CLASS: CommandParameter = parameter("class", "The class of the row, as the states write it. It is left out for the row of a group.");

/// The parameter of [`SET_VIEW`].
const VIEW_PARAMETERS: &[CommandParameter] = &[parameter("view", "The view: coverage, summary, risk-hotspots or log. It has to be given.")];

/// The parameter of [`GROUP_BY`].
const GROUPING_PARAMETERS: &[CommandParameter] = &[parameter(
    "grouping",
    "The grouping: none, assembly, or namespace-1, namespace-2 and so on for the number of parts of the namespace that a group stands for. It has to be given.",
)];

/// The parameter of the commands that filter.
const TEXT_PARAMETERS: &[CommandParameter] =
    &[parameter("text", "The text that the names of the listed ones have in them, whatever its capitals. An empty one lists all. It has to be given.")];

/// The parameters of [`SORT`].
const SORT_PARAMETERS: &[CommandParameter] = &[
    parameter(
        "column",
        "The column: name, covered-lines, uncovered-lines, coverable-lines, total-lines, line-coverage, covered-branches, total-branches or branch-coverage. It has to be given.",
    ),
    parameter("direction", "up for the beginning of the alphabet or the smallest number first, or down. It is up when left out."),
];

/// The parameter of [`CHOOSE_ASSEMBLY`].
const CHOICE_PARAMETERS: &[CommandParameter] = &[parameter("assembly", "The assembly whose methods are listed. It is left out for all assemblies.")];

/// The parameter of [`SET_COUNT`].
const COUNT_PARAMETERS: &[CommandParameter] = &[parameter("count", "How many methods are listed at most: 10, 100 or all. It has to be given.")];

/// Registers the commands of `view` and of the files `files`. Methods open in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
pub(crate) fn register_view_commands(
    app: &mut App,
    view: &Entity<CoverageView>,
    files: &Entity<ResultFiles>,
    documents: &Entity<DocumentWell>,
) -> Result<(), CommandError> {
    register_table_commands(app, view)?;
    register_row_commands(app, view)?;
    register_hotspot_commands(app, view, documents)?;
    register_file_commands(app, view, files)?;
    register_column_commands(app, ARRANGED_COLUMNS, |_| {})
}

/// Returns a handler that changes `view` by the arguments.
fn changing(
    view: &Entity<CoverageView>,
    change: impl Fn(&mut CoverageView, &CommandArguments, &mut Context<'_, CoverageView>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let changed = view.clone();
    Rc::new(move |arguments, run_app| changed.update(run_app, |this, context| change(this, arguments, context)))
}

/// Registers the commands that decide what the table shows.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
fn register_table_commands(app: &mut App, view: &Entity<CoverageView>) -> Result<(), CommandError> {
    let show = changing(view, |this, arguments, context| {
        let name = argument(arguments, "view")?;
        let shown = ShownView::from_name(name).ok_or_else(|| format!("view must be coverage, summary, risk-hotspots or log, not \"{name}\"."))?;
        this.show(shown, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SET_VIEW, "Choose View of Code Coverage").with_parameters(VIEW_PARAMETERS), Some(show))?;
    let group = changing(view, |this, arguments, context| {
        let name = argument(arguments, "grouping")?;
        let grouping = CoverageGrouping::from_name(name);
        this.group_by(grouping.ok_or_else(|| format!("grouping must be none, assembly or namespace- with a number, not \"{name}\"."))?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(GROUP_BY, "Group Classes").with_parameters(GROUPING_PARAMETERS), Some(group))?;
    let filter = changing(view, |this, arguments, context| {
        this.filter(argument(arguments, "text")?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(FILTER, "Filter Classes").with_parameters(TEXT_PARAMETERS), Some(filter))?;
    let sort = changing(view, |this, arguments, context| {
        this.sort(sorting_of(arguments)?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SORT, "Sort Classes").with_parameters(SORT_PARAMETERS), Some(sort))?;
    for (id, label, icon, is_folded) in [(COLLAPSE_ALL, "Collapse All", "collapse-all-groups", true), (EXPAND_ALL, "Expand All", "expand-all-groups", false)] {
        let fold = changing(view, move |this, _, context| {
            this.fold_all(is_folded, context);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(id, label).with_icon(icon), Some(fold))?;
    }
    Ok(())
}

/// Registers the commands for one row of the table.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
fn register_row_commands(app: &mut App, view: &Entity<CoverageView>) -> Result<(), CommandError> {
    let select = changing(view, |this, arguments, context| {
        let (name, class) = (group_name(arguments), arguments.get("class"));
        if let Some(known) = class {
            this.check_class(&name.assembly, known, context)?;
        }
        this.select_row(&name, class, selection_change(arguments)?, context)
    });
    let select_command = Command::new(SELECT_ROW, "Select Row of Code Coverage").with_parameters(&[GROUP_ASSEMBLY, GROUP_NAMESPACE, ROW_CLASS, SELECTION]);
    CommandDispatcher::register(app, select_command, Some(select))?;
    let toggle = changing(view, |this, arguments, context| this.toggle_group(group_name(arguments), context));
    let toggle_command = Command::new(TOGGLE_GROUP, "Collapse or Expand Group of Classes").with_parameters(&[GROUP_ASSEMBLY, GROUP_NAMESPACE]);
    CommandDispatcher::register(app, toggle_command, Some(toggle))?;
    let open = changing(view, |this, arguments, context| this.open_class(argument(arguments, "assembly")?, argument(arguments, "class")?, context));
    CommandDispatcher::register(app, Command::new(OPEN_CLASS, "Go To Class").with_parameters(&[ASSEMBLY, CLASS]), Some(open))
}

/// Registers the commands for the hotspots, whose methods open in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
fn register_hotspot_commands(app: &mut App, view: &Entity<CoverageView>, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let choose = changing(view, |this, arguments, context| this.choose_assembly(arguments.get("assembly").map(str::to_owned), context));
    let choose_command = Command::new(CHOOSE_ASSEMBLY, "Choose Assembly of Risk Hotspots").with_parameters(CHOICE_PARAMETERS);
    CommandDispatcher::register(app, choose_command, Some(choose))?;
    let set_count = changing(view, |this, arguments, context| {
        let name = argument(arguments, "count")?;
        this.set_count(HotspotCount::from_name(name).ok_or_else(|| format!("count must be 10, 100 or all, not \"{name}\"."))?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SET_COUNT, "Set Number of Risk Hotspots").with_parameters(COUNT_PARAMETERS), Some(set_count))?;
    let filter = changing(view, |this, arguments, context| {
        this.filter_hotspots(argument(arguments, "text")?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(FILTER_HOTSPOTS, "Filter Risk Hotspots").with_parameters(TEXT_PARAMETERS), Some(filter))?;
    let select = changing(view, |this, arguments, context| {
        let [assembly, class, method] = method_arguments(arguments)?;
        this.check_class(assembly, class, context)?;
        this.select_hotspot([assembly, class, method], selection_change(arguments)?, context)
    });
    let select_command = Command::new(SELECT_HOTSPOT, "Select Risk Hotspot").with_parameters(&[ASSEMBLY, CLASS, METHOD, SELECTION]);
    CommandDispatcher::register(app, select_command, Some(select))?;
    let (asked, well) = (view.clone(), documents.clone());
    let open: CommandHandler = Rc::new(move |arguments, run_app| {
        let [assembly, class, method] = method_arguments(arguments)?;
        let (path, position) = asked.read(run_app).method_place(assembly, class, method, run_app)?;
        open_source(&well, &path, position, run_app)
    });
    CommandDispatcher::register(app, Command::new(OPEN_METHOD, "Go To Method").with_parameters(&[ASSEMBLY, CLASS, METHOD]), Some(open))
}

/// Registers the commands that open the results of `view` as `files` (COVERAGE-080).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
fn register_file_commands(app: &mut App, view: &Entity<CoverageView>, files: &Entity<ResultFiles>) -> Result<(), CommandError> {
    let results = Command::new(OPEN_RESULTS_FILE, "Open Results File").with_icon("open-results-file");
    let written = files.clone();
    let open_results: CommandHandler = Rc::new(move |_, run_app| written.update(run_app, |this, context| this.open(ResultFile::Results, context)));
    CommandDispatcher::register(app, results, Some(open_results))?;
    let hotspots = Command::new(OPEN_HOTSPOTS_FILE, "Open Risk Hotspots File").with_icon("open-risk-hotspots-file");
    let listed = files.clone();
    let open_hotspots: CommandHandler = Rc::new(move |_, run_app| {
        let limits = hotspot_limits(run_app);
        listed.update(run_app, |this, context| this.open(ResultFile::Hotspots(limits), context))
    });
    CommandDispatcher::register(app, hotspots, Some(open_hotspots))?;
    for id in [OPEN_RESULTS_FILE, OPEN_HOTSPOTS_FILE] {
        let asked = view.clone();
        CommandDispatcher::set_enablement(app, id, Rc::new(move |asked_app| asked.read(asked_app).run().is_some()));
    }
    Ok(())
}

/// Returns the group that `arguments` name.
fn group_name(arguments: &CommandArguments) -> GroupName {
    GroupName { assembly: arguments.get("assembly").unwrap_or_default().to_owned(), namespace: arguments.get("namespace").map(str::to_owned) }
}

/// Returns the assembly, the class and the method that `arguments` name.
///
/// # Errors
///
/// Returns that one of them is missing.
fn method_arguments(arguments: &CommandArguments) -> Result<[&str; 3], String> {
    Ok([argument(arguments, "assembly")?, argument(arguments, "class")?, argument(arguments, "method")?])
}

/// Returns the value of the argument `name`.
///
/// # Errors
///
/// Returns that it is missing.
fn argument<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))
}

/// Returns what the argument `selection` says becomes of the other rows.
///
/// # Errors
///
/// Returns that there is no such way to select.
fn selection_change(arguments: &CommandArguments) -> Result<SelectionChange, String> {
    let Some(text) = arguments.get("selection") else { return Ok(SelectionChange::Only) };
    SelectionChange::from_name(text).ok_or_else(|| format!("selection must be only, toggle or range, not \"{text}\"."))
}

/// Returns the sorting that `arguments` name.
///
/// # Errors
///
/// Returns that the column is missing, or that there is no such column or direction.
fn sorting_of(arguments: &CommandArguments) -> Result<ColumnSorting, String> {
    let name = argument(arguments, "column")?;
    let column = COLUMNS.iter().copied().find(|column| *column == name);
    let column = column.ok_or_else(|| format!("There is no column called \"{name}\". There are: {}.", COLUMNS.join(", ")))?;
    let Some(text) = arguments.get("direction") else { return Ok(ColumnSorting { column, direction: SortDirection::Up }) };
    let direction = SortDirection::from_name(text).ok_or_else(|| format!("direction must be up or down, not \"{text}\"."))?;
    Ok(ColumnSorting { column, direction })
}
