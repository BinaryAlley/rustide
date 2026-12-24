//! The commands of the Task List and its context menu (TASKLIST-044, TASKLIST-061). All of them work without a window. None of their arguments is declared
//! as required: a command that misses one refuses with its own message, so that a tool which an agent calls without it answers as the command does.

use std::{collections::HashSet, ops::Range, path::PathBuf, rc::Rc};

use gpui::{App, AsyncApp, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_user_interface::{
    ColumnSorting, CommandDispatcher, CommandHandler, DocumentWell, FileAccess, SelectionChange, SettingsRegistry, SortDirection, StatusMessage, open_at_place,
};
use rustide_workspace::SourcePosition;

use crate::{
    task_column::{COLUMNS_SETTING, TaskColumn, arranged_columns},
    task_file::FileKey,
    task_grouping::GROUPING_SETTING,
    task_list::TaskPlace,
    task_list_service::TaskListService,
    task_view::{GroupColumn, TaskScope},
};

/// View > Task List: shows the window (TASKLIST-001).
const SHOW_TASK_LIST: CommandId = CommandId::new("view.task-list");
/// View > Next Task (TASKLIST-042).
const NEXT_TASK: CommandId = CommandId::new("view.next-task");
/// View > Previous Task (TASKLIST-042).
const PREVIOUS_TASK: CommandId = CommandId::new("view.previous-task");
/// Selects a task or the row of a group (TASKLIST-040).
pub(crate) const SELECT_ENTRY: CommandId = CommandId::new("task-list.select-entry");
/// Goes to a task (TASKLIST-041).
pub(crate) const OPEN_ENTRY: CommandId = CommandId::new("task-list.open-entry");
/// Toolbar: the scope of the list (TASKLIST-035).
pub(crate) const SET_SCOPE: CommandId = CommandId::new("task-list.set-scope");
/// Toolbar: the search box (TASKLIST-036).
pub(crate) const SEARCH: CommandId = CommandId::new("task-list.search");
/// Toolbar: Clear All Filters (TASKLIST-037).
pub(crate) const CLEAR_ALL_FILTERS: CommandId = CommandId::new("task-list.clear-all-filters");
/// The heading of a column: sorts the tasks by it (TASKLIST-031).
pub(crate) const SORT: CommandId = CommandId::new("task-list.sort");
/// Context menu: shows or hides a column (TASKLIST-033).
const TOGGLE_COLUMN: CommandId = CommandId::new("task-list.toggle-column");
/// Context menu: the column Project Rank, which is not there yet (TASKLIST-003).
const SHOW_PROJECT_RANK: CommandId = CommandId::new("task-list.show-project-rank");
/// Context menu: Lock column widths (TASKLIST-034).
const LOCK_COLUMN_WIDTHS: CommandId = CommandId::new("task-list.lock-column-widths");
/// Context menu: switches the groups by a column on or off (TASKLIST-038).
const GROUP_BY: CommandId = CommandId::new("task-list.group-by");
/// Collapses or expands a group (TASKLIST-038).
pub(crate) const TOGGLE_GROUP: CommandId = CommandId::new("task-list.toggle-group");
/// Context menu: Copy (TASKLIST-043).
pub(crate) const COPY: CommandId = CommandId::new("task-list.copy");

/// The key context of the Task List's window, where the shortcuts for its tasks work.
pub(crate) const TASK_LIST_KEY_CONTEXT: &str = "TaskList";

/// What [`SORT`] calls the direction that puts the order of the list back.
pub(crate) const UNSORTED: &str = "none";

/// What the status bar says when Next Task or Previous Task finds no task to go to (TASKLIST-042).
const NO_TASK_SHOWN: &str = "The Task List shows no task.";

/// The inputs of [`SELECT_ENTRY`].
const SELECT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "entry",
        description: "The id of a task, as the state task-list.entries lists it. Either this or group is given.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "group",
        description: "The group whose row is selected, as the state task-list.window calls it, in place of a task.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "selection",
        description: "What becomes of the other rows: only unselects them, toggle keeps them and turns the row itself around, range selects from the row selected last in another way up to this one and nothing else. It is only when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`OPEN_ENTRY`].
const ENTRY_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "entry",
    description: "The id of a task, as the state task-list.entries lists it. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`SET_SCOPE`].
const SCOPE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "scope",
    description: "The tasks that are shown: entire-solution, current-project (those of the active document's project), current-document, changed-documents (those of the open documents with unsaved changes) or open-documents. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`SEARCH`].
const TEXT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "The text that the shown tasks have in one of the columns shown, whatever its capitals. With an empty one all are shown. It has to be given, also when it is empty.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The inputs of [`SORT`].
const SORTING_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "column",
        description: "The column that the tasks are sorted by: priority, description, project, path, file, line or column. It can be left out with the direction none.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "direction",
        description: "up for the beginning of the alphabet, the smallest number or the highest priority first, down for the other end first, or none for the order of the list. It has to be given.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`TOGGLE_COLUMN`].
const COLUMN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column that is hidden if it is shown, and shown if it is hidden: priority, description, project, path, file, line or column. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`GROUP_BY`].
const GROUPING_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column whose groups are switched on or off: priority, project, path or file. The groups of a column that is switched on stand inside those of the columns before it. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`TOGGLE_GROUP`].
const GROUP_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "group",
    description: "The group that is collapsed if it is expanded, and expanded if it is collapsed, as the state task-list.window calls it. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// What a command of an agent that goes to a task is after (TASKLIST-076).
#[derive(Debug)]
enum AgentGoal {
    /// The task with this id, whose file is at this path.
    Task(u64, PathBuf),
    /// The task beside the one selected last.
    Beside {
        /// Whether it is the task after that one, and not the one before it.
        is_forward: bool,
    },
}

/// What a command of an agent that goes to a task does after it has returned (TASKLIST-076).
#[derive(Debug)]
struct AgentStep {
    /// The tasks.
    service: Entity<TaskListService>,
    /// Where the file of a task opens.
    documents: Entity<DocumentWell>,
    /// The files that the agent may use.
    access: FileAccess,
    /// The agent.
    runs_for: CommandOrigin,
}

impl AgentStep {
    /// Goes to the task `id`, whose file is at `path`, once a background thread has found that the agent may use the file that the path leads to now.
    ///
    /// # Errors
    ///
    /// Returns why nothing was opened and nothing selected: the sentence that the agent gets for the file, or what going to the task said.
    async fn go_to(&self, id: u64, path: PathBuf, app: &AsyncApp) -> Result<(), String> {
        let access = self.access.clone();
        app.background_executor().spawn(async move { access.check_on_disk(&path) }).await?;
        app.update(|open_app| CommandDispatcher::run_for(open_app, self.runs_for, |agent_app| go_to_task(&self.service, &self.documents, id, agent_app)))
    }

    /// Goes to the first task beside the one selected last that the agent can go to, forwards or backwards as `is_forward` says (TASKLIST-042). The
    /// tasks and the one to begin at are those of now, after the steps before this one.
    ///
    /// # Errors
    ///
    /// Returns the sentence of the status bar for no task to go to.
    async fn go_beside(&self, is_forward: bool, app: &AsyncApp) -> Result<(), String> {
        let (rows, from) = app.update(|read_app| {
            let tasks = self.service.read(read_app);
            (tasks.rows_of(self.runs_for).clone(), tasks.current_position(self.runs_for))
        });
        // Each file that cannot be opened is tried once.
        let mut refused: HashSet<&FileKey> = HashSet::new();
        for (task, _) in rows.tasks_beside(from, is_forward) {
            if refused.contains(&task.file.key) {
                continue;
            }
            match self.go_to(task.id, task.file.path.clone(), app).await {
                Ok(()) => return Ok(()),
                Err(reason) => {
                    tracing::debug!(reason, "a task was passed over");
                    refused.insert(&task.file.key);
                }
            }
        }
        Err(NO_TASK_SHOWN.to_owned())
    }
}

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_TASK_LIST, "Task List").with_shortcut("Ctrl+W, T").with_more_shortcuts(&["Ctrl+\\, T"]).with_icon("task-list")
}

/// Registers the commands of the Task List but the one that shows its window. They act on the tasks of `service` and open files in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_commands(app: &mut App, service: &Entity<TaskListService>, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    register_task_commands(app, service, documents)?;
    register_view_commands(app, service)?;
    register_column_commands(app, service)
}

/// Returns a handler that does `work` with the arguments once `service` knows that somebody asks for the list, which makes it begin to look for tasks
/// (TASKLIST-020) and decides whose list it is (TASKLIST-064).
fn asking(
    service: &Entity<TaskListService>,
    work: impl Fn(&CommandArguments, &Entity<TaskListService>, &mut App) -> Result<(), String> + 'static,
) -> CommandHandler {
    let asked = service.clone();
    Rc::new(move |arguments, handler_app| {
        ask(&asked, handler_app);
        work(arguments, &asked, handler_app)
    })
}

/// Tells `service` that whoever runs a command now asks for the list.
fn ask(service: &Entity<TaskListService>, app: &mut App) {
    let origin = CommandDispatcher::origin(app);
    service.update(app, |this, context| this.ask(origin, context));
}

/// Returns a handler that changes the list of `service` with the value of the argument `name`, which has to be there.
fn changing(
    service: &Entity<TaskListService>,
    name: &'static str,
    change: fn(&mut TaskListService, &str, &mut Context<'_, TaskListService>) -> Result<(), String>,
) -> CommandHandler {
    asking(service, move |arguments, asked, handler_app| {
        let value = argument(arguments, name)?;
        asked.update(handler_app, |this, context| change(this, value, context))
    })
}

/// Returns on whose behalf the command runs that is being handled. An agent's commands act on the tasks that automation gives, and a person's on every
/// task (TASKLIST-065).
fn origin(app: &App) -> CommandOrigin {
    CommandDispatcher::origin(app)
}

/// Registers the commands that select tasks, go to them and copy them (TASKLIST-040 to TASKLIST-043).
fn register_task_commands(app: &mut App, service: &Entity<TaskListService>, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let select = asking(service, |arguments, asked, handler_app| {
        let change = (selection_change(arguments)?, origin(handler_app));
        match (arguments.get("entry"), arguments.get("group")) {
            (Some(_), Some(_)) => Err("Either entry or group is given, not both.".to_owned()),
            (Some(text), None) => {
                let id = task_id(text)?;
                asked.update(handler_app, |this, context| this.select_task(id, change, context))
            }
            (None, Some(group)) => asked.update(handler_app, |this, context| this.select_group(group, change, context)),
            (None, None) => Err("The argument entry is missing.".to_owned()),
        }
    });
    CommandDispatcher::register(app, Command::new(SELECT_ENTRY, "Select Task").with_parameters(SELECT_PARAMETERS), Some(select))?;
    let opened_in = documents.clone();
    let open = asking(service, move |arguments, asked, handler_app| {
        let id = task_id(argument(arguments, "entry")?)?;
        let access = FileAccess::now(handler_app);
        if access.is_unrestricted() {
            return go_to_task(asked, &opened_in, id, handler_app);
        }
        // An id that is not known is refused at once. Whether the file may be opened is for the disk to say.
        let (path, _) = asked.read(handler_app).place_of(id, origin(handler_app))?;
        go_for_agent(asked, &opened_in, AgentGoal::Task(id, path), access, handler_app);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(OPEN_ENTRY, "Go To Task").with_parameters(ENTRY_PARAMETERS), Some(open))?;
    for (command, label, is_forward) in [(NEXT_TASK, "Next Task", true), (PREVIOUS_TASK, "Previous Task", false)] {
        let opened_beside = documents.clone();
        let go = asking(service, move |_, asked, handler_app| {
            go_beside(asked, &opened_beside, is_forward, handler_app);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(command, label), Some(go))?;
    }
    let copy = asking(service, |_, asked, handler_app| asked.read(handler_app).copy_selected(origin(handler_app), handler_app));
    let copy_command = Command::new(COPY, "Copy").with_shortcut("Ctrl+C").with_shortcut_context(TASK_LIST_KEY_CONTEXT).with_icon("copy");
    CommandDispatcher::register(app, copy_command, Some(copy))?;
    let copied = service.clone();
    CommandDispatcher::set_enablement(app, COPY, Rc::new(move |enabled_app| copied.read(enabled_app).has_selected_task(origin(enabled_app))));
    Ok(())
}

/// Registers the commands that decide which tasks are shown, and in which order and groups (TASKLIST-031, TASKLIST-035 to TASKLIST-038).
fn register_view_commands(app: &mut App, service: &Entity<TaskListService>) -> Result<(), CommandError> {
    let set_scope = changing(service, "scope", |this, name, context| {
        this.set_scope(TaskScope::from_argument(name)?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SET_SCOPE, "Scope").with_parameters(SCOPE_PARAMETERS), Some(set_scope))?;
    let search = changing(service, "text", |this, text, context| {
        this.set_search(text, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SEARCH, "Search Task List").with_parameters(TEXT_PARAMETERS), Some(search))?;
    let clear = asking(service, |_, asked, handler_app| {
        asked.update(handler_app, TaskListService::clear_filters);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CLEAR_ALL_FILTERS, "Clear All Filters").with_icon("clear-all-filters"), Some(clear))?;
    let cleared = service.clone();
    CommandDispatcher::set_enablement(app, CLEAR_ALL_FILTERS, Rc::new(move |enabled_app| cleared.read(enabled_app).has_filters_to_clear()));
    let sort = asking(service, |arguments, asked, handler_app| {
        let sorting = sorting_of(arguments)?;
        asked.update(handler_app, |this, context| this.sort(sorting, context));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SORT, "Sort Task List").with_parameters(SORTING_PARAMETERS), Some(sort))?;
    let group = asking(service, |arguments, _, handler_app| {
        let column = GroupColumn::from_argument(argument(arguments, "column")?)?;
        let grouping = SettingsRegistry::get(handler_app, &GROUPING_SETTING);
        SettingsRegistry::set(handler_app, &GROUPING_SETTING, grouping.with_toggled(column));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(GROUP_BY, "Group Task List").with_parameters(GROUPING_PARAMETERS), Some(group))?;
    let toggle_group = changing(service, "group", |this, identity, context| this.toggle_group(identity, origin(context), context));
    let toggle_command = Command::new(TOGGLE_GROUP, "Collapse or Expand Group of Tasks").with_parameters(GROUP_PARAMETERS);
    CommandDispatcher::register(app, toggle_command, Some(toggle_group))
}

/// Registers the commands that change the columns (TASKLIST-032 to TASKLIST-034, LISTCOL-011), and the one for the column that is not there yet.
fn register_column_commands(app: &mut App, service: &Entity<TaskListService>) -> Result<(), CommandError> {
    let toggle = asking(service, |arguments, _, handler_app| {
        let column = TaskColumn::from_argument(argument(arguments, "column")?)?;
        let arrangement = column.toggled_in(SettingsRegistry::get(handler_app, &COLUMNS_SETTING));
        SettingsRegistry::set(handler_app, &COLUMNS_SETTING, arrangement);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_COLUMN, "Show or Hide Task List Column").with_parameters(COLUMN_PARAMETERS), Some(toggle))?;
    let lock = asking(service, |_, _, handler_app| {
        let arrangement = SettingsRegistry::get(handler_app, &COLUMNS_SETTING).with_toggled_lock();
        SettingsRegistry::set(handler_app, &COLUMNS_SETTING, arrangement);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(LOCK_COLUMN_WIDTHS, "Lock column widths"), Some(lock))?;
    let asked = service.clone();
    rustide_user_interface::register_column_commands(app, arranged_columns(), move |run_app| ask(&asked, run_app))?;
    // It needs the references between the projects, which the session does not give to features yet.
    CommandDispatcher::register(app, Command::new(SHOW_PROJECT_RANK, "Project Rank").not_implemented(), None)
}

/// Returns the context menu of a task, of a heading and of the empty part of the list, as it is now (TASKLIST-044): with a check mark for each column
/// shown, for each column of the groups and for the lock. The columns of the groups come first in their submenu, from the outermost to the innermost.
pub(crate) fn context_menu(app: &App) -> Vec<MenuItem> {
    let arrangement = SettingsRegistry::get(app, &COLUMNS_SETTING);
    let grouping = SettingsRegistry::get(app, &GROUPING_SETTING);
    let column_rows = |column: TaskColumn| {
        let row = MenuCommandRow::new(TOGGLE_COLUMN).with_argument("column", column.id()).with_label(column.label());
        let shown = MenuItem::CommandRow(row.with_check_mark(!column.is_hidden(&arrangement)));
        // Project Rank stands behind Project.
        if column == TaskColumn::Project { vec![shown, MenuItem::Command(SHOW_PROJECT_RANK)] } else { vec![shown] }
    };
    let group_row = |column: GroupColumn| {
        let row = MenuCommandRow::new(GROUP_BY).with_argument("column", column.name()).with_label(column.label());
        MenuItem::CommandRow(row.with_check_mark(grouping.has(column)))
    };
    let group_columns = grouping.levels().chain(GroupColumn::ALL.into_iter().filter(|column| !grouping.has(*column)));
    vec![
        MenuItem::Submenu { label: "Show Columns", items: TaskColumn::ALL.into_iter().flat_map(column_rows).collect() },
        MenuItem::Submenu { label: "Grouping", items: group_columns.map(group_row).collect() },
        MenuItem::CommandRow(MenuCommandRow::new(LOCK_COLUMN_WIDTHS).with_check_mark(arrangement.are_widths_locked())),
        MenuItem::Separator,
        MenuItem::Command(COPY),
        MenuItem::Separator,
        MenuItem::Command(NEXT_TASK),
        MenuItem::Command(PREVIOUS_TASK),
    ]
}

/// Returns the context menu as the state of the window gives it (TASKLIST-073): that of [`context_menu`], with Copy disabled while no task that automation
/// gives is selected, whatever a person has selected. An enabled row would tell that one of the other tasks is selected.
pub(crate) fn given_context_menu(service: &TaskListService, app: &App) -> Vec<MenuItem> {
    let mut items = context_menu(app);
    if !service.has_selected_task(CommandOrigin::Agent(None)) {
        for item in &mut items {
            if matches!(item, MenuItem::Command(COPY)) {
                *item = MenuItem::DisabledCommand(COPY);
            }
        }
    }
    items
}

/// Goes to the task after the one selected last, or to the one before it unless `is_forward`, in the order shown, and selects it (TASKLIST-042). For an
/// agent these are the tasks that automation gives (TASKLIST-065), and the disk is asked before a file opens (TASKLIST-076). A task whose file cannot be
/// opened is passed over. When no task is left the status bar says so, unless that would tell automation of tasks that it is not given (TASKLIST-075).
fn go_beside(service: &Entity<TaskListService>, documents: &Entity<DocumentWell>, is_forward: bool, app: &mut App) {
    let runs_for = origin(app);
    let (rows, from) = {
        let tasks = service.read(app);
        (tasks.rows_of(runs_for).clone(), tasks.current_position(runs_for))
    };
    let access = FileAccess::now(app);
    if !access.is_unrestricted() {
        // With no task given there is nothing to ask the disk for, and the agent is told at once.
        if rows.tasks_beside(from, is_forward).next().is_none() {
            StatusMessage::set(app, NO_TASK_SHOWN);
        } else {
            go_for_agent(service, documents, AgentGoal::Beside { is_forward }, access, app);
        }
        return;
    }
    // Each file that cannot be opened is tried once.
    let mut refused: HashSet<&FileKey> = HashSet::new();
    for (task, place) in rows.tasks_beside(from, is_forward) {
        if refused.contains(&task.file.key) {
            continue;
        }
        match open_at_place(documents, &task.file.path, Some(caret_at(place)), app) {
            Ok(()) => {
                let id = task.id;
                service.update(app, |this, context| this.select_if_shown(id, runs_for, context));
                return;
            }
            Err(reason) => {
                tracing::debug!(reason, "a task was passed over");
                refused.insert(&task.file.key);
            }
        }
    }
    // Automation reads the status bar, and the sentence is about the list that the person sees.
    if service.read(app).gives_every_task() {
        StatusMessage::set(app, NO_TASK_SHOWN);
    }
}

/// Opens the file of the task `id` with the caret at the task, and selects the task, on behalf of whoever runs this (TASKLIST-041).
///
/// # Errors
///
/// Returns why nothing was opened and nothing selected: no task has that id, which is so for an agent when automation does not give the task, or the one
/// who runs this may not open the file (TASKLIST-065).
fn go_to_task(service: &Entity<TaskListService>, documents: &Entity<DocumentWell>, id: u64, app: &mut App) -> Result<(), String> {
    let runs_for = origin(app);
    let (path, place) = service.read(app).place_of(id, runs_for)?;
    open_at_place(documents, &path, Some(caret_at(place)), app)?;
    service.update(app, |this, context| this.select_if_shown(id, runs_for, context));
    Ok(())
}

/// Goes to `goal` for the agent that runs the command being handled, which may use the files that `access` allows (TASKLIST-076). The command returns
/// first: the step waits for those of the commands of agents before it, and asks the disk on a background thread before a file opens. Its outcome comes
/// too late for the command's, so the status bar says why it went nowhere.
fn go_for_agent(service: &Entity<TaskListService>, documents: &Entity<DocumentWell>, goal: AgentGoal, access: FileAccess, app: &mut App) {
    let (runs_for, opened_in) = (origin(app), documents.clone());
    service.update(app, |this, context| {
        this.chain_agent_step(|earlier| {
            context.spawn(async move |asked, task_app| {
                if let Some(earlier_step) = earlier {
                    earlier_step.await;
                }
                let Some(tasks) = asked.upgrade() else { return };
                let step = AgentStep { service: tasks, documents: opened_in, access, runs_for };
                let outcome = match goal {
                    AgentGoal::Task(id, path) => step.go_to(id, path, task_app).await,
                    AgentGoal::Beside { is_forward } => step.go_beside(is_forward, task_app).await,
                };
                if let Err(reason) = outcome {
                    task_app.update(|said_app| StatusMessage::set(said_app, reason));
                }
            })
        });
    });
}

/// Returns the empty selection before the token at `place`, which puts the caret there.
fn caret_at(place: TaskPlace) -> Range<SourcePosition> {
    let position = SourcePosition { line: place.line, column: Some(place.column) };
    position..position
}

/// Returns the value of the argument `name`.
///
/// # Errors
///
/// Returns that it is missing.
fn argument<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))
}

/// Returns the id of a task that `text` is.
///
/// # Errors
///
/// Returns that it is no id.
fn task_id(text: &str) -> Result<u64, String> {
    text.parse().map_err(|_| format!("entry must be the id of a task, not \"{text}\"."))
}

/// Returns what the argument `selection` says becomes of the other rows: they are unselected when it is left out.
///
/// # Errors
///
/// Returns that there is no such way to select.
fn selection_change(arguments: &CommandArguments) -> Result<SelectionChange, String> {
    let Some(text) = arguments.get("selection") else { return Ok(SelectionChange::Only) };
    SelectionChange::from_name(text).ok_or_else(|| format!("selection must be only, toggle or range, not \"{text}\"."))
}

/// Returns the sorting that the arguments of [`SORT`] name, which is `None` for the order of the list.
///
/// # Errors
///
/// Returns that there is no such column or direction, or that one of them is missing.
fn sorting_of(arguments: &CommandArguments) -> Result<Option<ColumnSorting>, String> {
    let column = arguments.get("column").map(TaskColumn::from_argument).transpose()?;
    let name = argument(arguments, "direction")?;
    if name == UNSORTED {
        return Ok(None);
    }
    let direction = SortDirection::from_name(name).ok_or_else(|| format!("direction must be up, down or none, not \"{name}\"."))?;
    Ok(Some(ColumnSorting { column: column.ok_or_else(|| "The argument column is missing.".to_owned())?.id(), direction }))
}

#[cfg(test)]
#[path = "../tests/unit/window_commands.rs"]
mod tests;
