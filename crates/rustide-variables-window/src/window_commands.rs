//! The commands of the windows and their context menu (VARIABLES-032, VARIABLES-069). All of them work without a window. No argument is declared as required: a
//! command that misses one refuses with its own message, so that a tool which an agent calls without it answers as the command does.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{
    AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind, PermissionNeed,
};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, SelectionChange, SettingsRegistry, register_column_commands, show_tool_window,
};

use crate::{
    variable_column::{VariableColumn, arranged_columns},
    variables_list::VariablesList,
    variables_service::{HEXADECIMAL, VariablesService},
    variables_window_kind::VariablesWindowKind,
    watch_commands::{CLEAR, PASTE, REMOVE},
    watch_number::WatchNumber,
};

/// Selects a row.
pub(crate) const SELECT_ROW: CommandId = CommandId::new("variables.select-row");
/// Opens or closes a row.
pub(crate) const TOGGLE_ROW: CommandId = CommandId::new("variables.toggle-row");
/// Context menu: Copy.
pub(crate) const COPY: CommandId = CommandId::new("variables.copy");
/// Context menu: Edit Value.
pub(crate) const EDIT_VALUE: CommandId = CommandId::new("variables.edit-value");
/// Context menu: Copy Value.
const COPY_VALUE: CommandId = CommandId::new("variables.copy-value");
/// Context menu: Add Watch.
const ADD_WATCH: CommandId = CommandId::new("variables.add-watch");
/// Context menu: Select All.
pub(crate) const SELECT_ALL: CommandId = CommandId::new("variables.select-all");
/// Context menu: Insert Conditional Breakpoint (stage 3).
const INSERT_CONDITIONAL_BREAKPOINT: CommandId = CommandId::new("variables.insert-conditional-breakpoint");
/// Context menu: Insert Tracepoint (stage 3).
const INSERT_TRACEPOINT: CommandId = CommandId::new("variables.insert-tracepoint");
/// Context menu: Break When Value Changes (stage 3).
const BREAK_WHEN_VALUE_CHANGES: CommandId = CommandId::new("variables.break-when-value-changes");
/// Context menu: Pin Member as Favorite (stage 3).
const PIN_MEMBER: CommandId = CommandId::new("variables.pin-member");
/// Toolbar and context menu: Show Only Pinned Members (stage 3).
pub(crate) const SHOW_ONLY_PINNED: CommandId = CommandId::new("variables.show-only-pinned");
/// Toolbar and context menu: Show Pinned Member Names in Values (stage 3).
pub(crate) const SHOW_PINNED_NAMES: CommandId = CommandId::new("variables.show-pinned-names");
/// Context menu: Hexadecimal Display.
const TOGGLE_HEXADECIMAL: CommandId = CommandId::new("variables.toggle-hexadecimal");
/// Context menu: Collapse Parent.
const COLLAPSE_PARENT: CommandId = CommandId::new("variables.collapse-parent");
/// Context menu: Go To Source Code (stage 2).
const GO_TO_SOURCE: CommandId = CommandId::new("variables.go-to-source");
/// Toolbar: the search box (stage 2).
pub(crate) const SEARCH: CommandId = CommandId::new("variables.search");
/// Toolbar: the previous match (stage 2).
pub(crate) const SEARCH_PREVIOUS: CommandId = CommandId::new("variables.search-previous");
/// Toolbar: the next match (stage 2).
pub(crate) const SEARCH_NEXT: CommandId = CommandId::new("variables.search-next");
/// Toolbar: how deep the search looks (stage 2).
pub(crate) const SEARCH_DEPTH: CommandId = CommandId::new("variables.search-depth");

/// The key context of the windows, where the shortcuts for their rows work.
pub(crate) const VARIABLES_KEY_CONTEXT: &str = "Variables";

/// What an agent needs for a command that tells something of what a program holds, if only by whether it is done (VARIABLES-069).
const READS_PROGRAM: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]);

/// What an agent needs for a command that also runs code of the program (VARIABLES-071).
const RUNS_AND_READS_PROGRAM: AgentAccess =
    AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]);

/// The argument that names a window.
const WINDOW_PARAMETER: CommandParameter = CommandParameter {
    name: "window",
    description: "The window: locals, autos, or watch-1 to watch-4, or quick-watch for the dialog. Without it, the one that was used last.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// The argument that names a row.
const ROW_PARAMETER: CommandParameter = CommandParameter {
    name: "row",
    description: "The id of a row, as the state of its window, such as debug.locals, or debug.value-at-pointer has it. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// The argument that names a window or the box, for the command that opens rows of both.
const LIST_PARAMETER: CommandParameter = CommandParameter {
    name: "window",
    description: "Where the row is: locals, autos, or watch-1 to watch-4, quick-watch for the dialog, or value for the box with the value at the pointer. Without it, the window that was used last.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// The input of the commands for what is selected.
pub(crate) const WINDOW_PARAMETERS: &[CommandParameter] = &[WINDOW_PARAMETER];

/// The argument that names the row whose value is changed or whose expression is watched.
const CHOSEN_ROW_PARAMETER: CommandParameter =
    CommandParameter { name: "row", description: "The id of a row, as the state of its window has it. Without it, the selected one.", ..ROW_PARAMETER };

/// The inputs of [`EDIT_VALUE`].
const EDIT_PARAMETERS: &[CommandParameter] = &[
    CHOSEN_ROW_PARAMETER,
    CommandParameter {
        name: "text",
        description: "What stands in the text box, with the caret at its end: an expression. Without it, the whole value, selected.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    WINDOW_PARAMETER,
];

/// The inputs of [`TOGGLE_ROW`].
const ROW_PARAMETERS: &[CommandParameter] = &[ROW_PARAMETER, LIST_PARAMETER];

/// The inputs of [`SELECT_ROW`].
const SELECT_PARAMETERS: &[CommandParameter] = &[
    ROW_PARAMETER,
    CommandParameter {
        name: "selection",
        description: "What happens to the rows selected before: only selects this row alone, toggle turns this one around, range selects all up to it. Without it, only.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    WINDOW_PARAMETER,
];

/// Registers the commands of the windows but those that show them. They act on `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_commands(app: &mut App, service: &Entity<VariablesService>) -> Result<(), CommandError> {
    register_row_commands(app, service)?;
    register_copy_commands(app, service)?;
    register_value_commands(app, service)?;
    let toggle: CommandHandler = Rc::new(|_, handler_app| {
        let is_on = SettingsRegistry::get(handler_app, &HEXADECIMAL);
        SettingsRegistry::set(handler_app, &HEXADECIMAL, !is_on);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_HEXADECIMAL, "Hexadecimal Display"), Some(toggle))?;
    for command in later_commands() {
        CommandDispatcher::register(app, command.not_implemented(), None)?;
    }
    register_column_commands(app, arranged_columns(), |_| {})
}

/// Returns the commands of the stages that come later. Those that will run code of the program or change what it does name the permissions that this needs.
fn later_commands() -> [Command; 11] {
    [
        Command::new(INSERT_CONDITIONAL_BREAKPOINT, "Insert Conditional Breakpoint").with_agent_access(RUNS_AND_READS_PROGRAM),
        Command::new(INSERT_TRACEPOINT, "Insert Tracepoint").with_agent_access(RUNS_AND_READS_PROGRAM),
        Command::new(BREAK_WHEN_VALUE_CHANGES, "Break When Value Changes").with_agent_access(RUNS_AND_READS_PROGRAM),
        Command::new(PIN_MEMBER, "Pin Member as Favorite").with_agent_access(READS_PROGRAM),
        Command::new(SHOW_ONLY_PINNED, "Show Only Pinned Members"),
        Command::new(SHOW_PINNED_NAMES, "Show Pinned Member Names in Values"),
        Command::new(GO_TO_SOURCE, "Go To Source Code").with_agent_access(READS_PROGRAM),
        // A search opens rows to look into them.
        Command::new(SEARCH, "Search Variables").with_agent_access(RUNS_AND_READS_PROGRAM),
        Command::new(SEARCH_PREVIOUS, "Previous Found Variable").with_agent_access(RUNS_AND_READS_PROGRAM),
        Command::new(SEARCH_NEXT, "Next Found Variable").with_agent_access(RUNS_AND_READS_PROGRAM),
        Command::new(SEARCH_DEPTH, "Search Depth of Variables"),
    ]
}

/// Registers the commands that change the value of a row and watch its expression (VARIABLES-082, VARIABLES-133).
fn register_value_commands(app: &mut App, service: &Entity<VariablesService>) -> Result<(), CommandError> {
    let edit = acting(service, |this, kind, arguments, context| this.edit_value(kind, arguments.get("row"), arguments.get("text"), context));
    let edit_command = Command::new(EDIT_VALUE, "Edit Value").with_parameters(EDIT_PARAMETERS).with_agent_access(RUNS_AND_READS_PROGRAM);
    CommandDispatcher::register(app, edit_command.with_shortcut("F2").with_shortcut_context(VARIABLES_KEY_CONTEXT), Some(edit))?;
    let watching = service.clone();
    let add: CommandHandler = Rc::new(move |arguments, handler_app| {
        let added = watching.update(handler_app, |this, context| {
            let number = this.add_watch_of_row(window_argument(this, arguments)?, arguments.get("row"), context)?;
            Ok::<_, String>(this.watches.services.as_ref().map(|services| (services.docking.clone(), number)))
        });
        // The windows are shown while nothing of theirs is being changed.
        added?.map_or(Ok(()), |(docking, number)| show_tool_window(&docking, number.tool_window(), handler_app))
    });
    let add_command = Command::new(ADD_WATCH, "Add Watch").with_icon("quick-watch").with_parameters(&[CHOSEN_ROW_PARAMETER, WINDOW_PARAMETER]);
    CommandDispatcher::register(app, add_command.with_agent_access(RUNS_AND_READS_PROGRAM), Some(add))
}

/// Returns the window that the arguments name, or the one of `service` that was used last.
///
/// # Errors
///
/// Returns that there is no such window, or that it is the dialog and that is not open.
pub(crate) fn window_argument(service: &VariablesService, arguments: &CommandArguments) -> Result<VariablesWindowKind, String> {
    let Some(name) = arguments.get("window") else { return Ok(service.last_used()) };
    let kind = VariablesWindowKind::from_name(name);
    let kind = kind.ok_or_else(|| format!("window must be locals or autos, or watch-1 to watch-4, or quick-watch, not \"{name}\"."))?;
    service.check_is_there(kind)?;
    Ok(kind)
}

/// Returns a handler that does `work` on `service` with the window that the arguments name and the arguments.
pub(crate) fn acting(
    service: &Entity<VariablesService>,
    work: impl Fn(&mut VariablesService, VariablesWindowKind, &CommandArguments, &mut Context<'_, VariablesService>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments, handler_app| {
        acted_on.update(handler_app, |this, context| {
            let kind = window_argument(this, arguments)?;
            work(this, kind, arguments, context)
        })
    })
}

/// Registers the commands that select, open and close rows (VARIABLES-067).
fn register_row_commands(app: &mut App, service: &Entity<VariablesService>) -> Result<(), CommandError> {
    let select = acting(service, |this, kind, arguments, context| {
        let change = match arguments.get("selection") {
            Some(name) => SelectionChange::from_name(name).ok_or_else(|| format!("selection must be only, toggle or range, not \"{name}\"."))?,
            None => SelectionChange::Only,
        };
        this.select(kind, row_argument(arguments)?, change, context)
    });
    let select_command = Command::new(SELECT_ROW, "Select Variable").with_parameters(SELECT_PARAMETERS).with_agent_access(READS_PROGRAM);
    CommandDispatcher::register(app, select_command, Some(select))?;
    let toggled = service.clone();
    let toggle: CommandHandler = Rc::new(move |arguments, handler_app| {
        toggled.update(handler_app, |this, context| {
            let list = match arguments.get("window") {
                Some(name) => {
                    let list = VariablesList::from_name(name);
                    list.ok_or_else(|| format!("window must be locals, autos, watch-1 to watch-4, quick-watch, or value, not \"{name}\"."))?
                }
                None => this.last_used().into(),
            };
            if let VariablesList::Window(kind) = list {
                this.check_is_there(kind)?;
            }
            this.toggle(list, row_argument(arguments)?, context)
        })
    });
    let toggle_command = Command::new(TOGGLE_ROW, "Open or Close Variable").with_parameters(ROW_PARAMETERS).with_agent_access(RUNS_AND_READS_PROGRAM);
    CommandDispatcher::register(app, toggle_command, Some(toggle))?;
    let collapse = acting(service, |this, kind, _, context| this.collapse_parent(kind, context));
    let collapse_command = Command::new(COLLAPSE_PARENT, "Collapse Parent").with_parameters(WINDOW_PARAMETERS).with_agent_access(READS_PROGRAM);
    CommandDispatcher::register(app, collapse_command, Some(collapse))
}

/// Registers the commands for the selected rows, which are disabled while the window has no rows (VARIABLES-067).
fn register_copy_commands(app: &mut App, service: &Entity<VariablesService>) -> Result<(), CommandError> {
    let of_rows = |id: CommandId, label: &'static str| Command::new(id, label).with_parameters(WINDOW_PARAMETERS).with_agent_access(READS_PROGRAM);
    let copy = acting(service, |this, kind, _, context| this.copy(kind, &VariableColumn::ALL, context));
    let copy_command = of_rows(COPY, "Copy").with_icon("copy").with_shortcut("Ctrl+C").with_shortcut_context(VARIABLES_KEY_CONTEXT);
    CommandDispatcher::register(app, copy_command, Some(copy))?;
    let copy_value = acting(service, |this, kind, _, context| this.copy(kind, &[VariableColumn::Value], context));
    CommandDispatcher::register(app, of_rows(COPY_VALUE, "Copy Value"), Some(copy_value))?;
    let select_all = acting(service, |this, kind, _, context| {
        this.select_all(kind, context);
        Ok(())
    });
    let select_command = of_rows(SELECT_ALL, "Select All").with_icon("select-all").with_shortcut("Ctrl+A").with_shortcut_context(VARIABLES_KEY_CONTEXT);
    CommandDispatcher::register(app, select_command, Some(select_all))
}

/// Returns the context menu of the window `kind` as it is now (VARIABLES-032), with three rows more in a Watch (VARIABLES-094).
pub(crate) fn context_menu(service: &VariablesService, kind: VariablesWindowKind, app: &App) -> Vec<MenuItem> {
    let row = |id: CommandId| MenuCommandRow::new(id).with_argument("window", kind.name());
    let in_this_window = |id: CommandId| MenuItem::CommandRow(row(id));
    let in_watch = |id: CommandId, label: &'static str, can_be_done: fn(&VariablesService, WatchNumber) -> bool| {
        kind.watch().map(|number| MenuItem::CommandRow(row(id).with_label(label).available_when(!service.watches.is_locked && can_be_done(service, number))))
    };
    let view = service.view(kind);
    let selected = view.selection.current_selected(&view.rows);
    let can_edit = selected.is_some_and(|key| service.can_edit_value(kind, key, app).unwrap_or(false));
    let can_watch = !service.watches.is_locked && selected.and_then(|key| view.rows.row_of(key)).is_some_and(|chosen| chosen.expression().is_some());
    let mut items = vec![in_this_window(COPY)];
    items.extend(in_watch(PASTE, "Paste", |_, _| true));
    items.extend([
        MenuItem::Separator,
        MenuItem::CommandRow(row(EDIT_VALUE).available_when(can_edit).without_shortcut()),
        in_this_window(COPY_VALUE),
        MenuItem::CommandRow(row(ADD_WATCH).available_when(can_watch)),
    ]);
    items.extend(in_watch(REMOVE, "Delete Watch", VariablesService::has_selected_watch));
    items.push(in_this_window(SELECT_ALL));
    items.extend(in_watch(CLEAR, "Clear All", |shown, number| !shown.watches.lists.of(number).is_empty()));
    items.extend(rows_of_all_windows(service.is_hexadecimal(), kind));
    items
}

/// Returns the rows of the context menu below those for the selected rows, which are the same in every window but for the window `kind` that they act on.
fn rows_of_all_windows(is_hexadecimal: bool, kind: VariablesWindowKind) -> [MenuItem; 14] {
    [
        MenuItem::Separator,
        MenuItem::Command(INSERT_CONDITIONAL_BREAKPOINT),
        MenuItem::Command(INSERT_TRACEPOINT),
        MenuItem::Command(BREAK_WHEN_VALUE_CHANGES),
        MenuItem::Separator,
        MenuItem::Command(PIN_MEMBER),
        MenuItem::Command(SHOW_ONLY_PINNED),
        MenuItem::Command(SHOW_PINNED_NAMES),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_HEXADECIMAL).with_check_mark(is_hexadecimal)),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(COLLAPSE_PARENT).with_argument("window", kind.name())),
        MenuItem::Separator,
        MenuItem::Command(GO_TO_SOURCE),
    ]
}

/// Returns the row that the arguments name.
///
/// # Errors
///
/// Returns that none is given.
pub(crate) fn row_argument(arguments: &CommandArguments) -> Result<&str, String> {
    arguments.get("row").ok_or_else(|| "The argument row is missing.".to_owned())
}
