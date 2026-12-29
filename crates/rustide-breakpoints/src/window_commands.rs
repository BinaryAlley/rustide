//! The commands of the Breakpoints window (BREAKPOINT-041, BREAKPOINT-042, BREAKPOINT-061 to BREAKPOINT-069, BREAKPOINT-074). All of them work without a
//! window. None of their arguments is declared as required: a command that misses one refuses with its own message, so that a tool which an agent calls
//! without it answers as the command does.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{
    ColumnSorting, CommandDispatcher, CommandHandler, DocumentWell, SelectionChange, SettingsRegistry, SortDirection, open_source, register_column_commands,
};

use crate::{
    breakpoint_column::{BreakpointColumn, COLUMNS_SETTING, arranged_columns},
    breakpoint_commands::SWITCHES_ON,
    breakpoints_view::BreakpointsView,
    open_menu::OpenMenu,
    row_argument::{CHARACTER_PARAMETER, FILE_PARAMETER, GROUP_PARAMETER, LINE_PARAMETER, RowArgument},
    words_dialog::open_words_dialog,
    words_form::{WordsForm, WordsPurpose},
};

/// Debug > Windows > Breakpoints: shows the window.
const SHOW_BREAKPOINTS: CommandId = CommandId::new("view.breakpoints");
/// Selects a row.
pub(crate) const SELECT_ROW: CommandId = CommandId::new("breakpoints.select-row");
/// Selects every row.
const SELECT_ALL: CommandId = CommandId::new("breakpoints.select-all");
/// Goes to the search box.
const FOCUS_SEARCH: CommandId = CommandId::new("breakpoints.focus-search");
/// Opens or closes a group.
pub(crate) const TOGGLE_GROUP: CommandId = CommandId::new("breakpoints.toggle-group");
/// Switches a breakpoint or a group.
pub(crate) const SET_ENABLED: CommandId = CommandId::new("breakpoints.set-enabled");
/// Switches what is selected.
const SWITCH_SELECTED: CommandId = CommandId::new("breakpoints.switch-selected");
/// Toolbar and menu of a row: Delete.
pub(crate) const DELETE: CommandId = CommandId::new("breakpoints.delete");
/// Toolbar: Delete All.
pub(crate) const DELETE_SHOWN: CommandId = CommandId::new("breakpoints.delete-shown");
/// Toolbar: Disable All.
pub(crate) const DISABLE_SHOWN: CommandId = CommandId::new("breakpoints.disable-shown");
/// Toolbar: Enable All.
pub(crate) const ENABLE_SHOWN: CommandId = CommandId::new("breakpoints.enable-shown");
/// Toolbar: Undo, which does nothing yet.
pub(crate) const UNDO: CommandId = CommandId::new("breakpoints.undo");
/// Toolbar: Redo, which does nothing yet.
pub(crate) const REDO: CommandId = CommandId::new("breakpoints.redo");
/// Toolbar and menu of a row: Go To Source Code.
pub(crate) const GO_TO_SOURCE: CommandId = CommandId::new("breakpoints.go-to-source");
/// Toolbar and menu of a row: Go To Disassembly, which does nothing yet.
pub(crate) const GO_TO_DISASSEMBLY: CommandId = CommandId::new("breakpoints.go-to-disassembly");
/// Toolbar: the search box.
pub(crate) const SEARCH: CommandId = CommandId::new("breakpoints.search");
/// Menu of a row: Sort by.
pub(crate) const SORT: CommandId = CommandId::new("breakpoints.sort");
/// Show Columns: shows or hides a column.
pub(crate) const TOGGLE_COLUMN: CommandId = CommandId::new("breakpoints.toggle-column");
/// Show Columns: the columns that Rustide has nothing to say in yet.
pub(crate) const SHOW_LATER_COLUMN: CommandId = CommandId::new("breakpoints.show-later-column");
/// Toolbar: opens the menu New.
pub(crate) const OPEN_NEW_MENU: CommandId = CommandId::new("breakpoints.open-new-menu");
/// Toolbar: opens the menu Show Columns.
pub(crate) const OPEN_COLUMNS_MENU: CommandId = CommandId::new("breakpoints.open-columns-menu");
/// New: Breakpoint group.
pub(crate) const NEW_GROUP: CommandId = CommandId::new("debug.new-breakpoint-group");
/// New: Function Breakpoint, which does nothing yet.
pub(crate) const NEW_FUNCTION: CommandId = CommandId::new("debug.new-function-breakpoint");
/// New: Data Breakpoint, which does nothing yet.
pub(crate) const NEW_DATA: CommandId = CommandId::new("debug.new-data-breakpoint");
/// Menu of a row: puts what is selected into a new group.
pub(crate) const ADD_TO_NEW_GROUP: CommandId = CommandId::new("breakpoints.add-to-new-group");
/// Menu of a row: puts what is selected into a group, or into none.
pub(crate) const ADD_TO_GROUP: CommandId = CommandId::new("breakpoints.add-to-group");
/// Menu of a row: Edit labels.
pub(crate) const EDIT_LABELS: CommandId = CommandId::new("breakpoints.edit-labels");
/// The dialogs: types into the text box.
pub(crate) const SET_DIALOG_TEXT: CommandId = CommandId::new("breakpoints.set-dialog-text");
/// The dialog for labels: Add (BREAKPOINT-069).
pub(crate) const ADD_DIALOG_LABEL: CommandId = CommandId::new("breakpoints.add-dialog-label");
/// The dialog for labels: the check box of one.
pub(crate) const TOGGLE_DIALOG_LABEL: CommandId = CommandId::new("breakpoints.toggle-dialog-label");
/// The dialogs: OK.
pub(crate) const CONFIRM_DIALOG: CommandId = CommandId::new("breakpoints.confirm-dialog");
/// The dialogs: Cancel.
pub(crate) const CANCEL_DIALOG: CommandId = CommandId::new("breakpoints.cancel-dialog");
/// The dialog New Breakpoint Group: its check box, which does nothing yet (BREAKPOINT-067).
pub(crate) const DEPEND_ON_BREAKPOINT: CommandId = CommandId::new("breakpoints.enable-group-after-breakpoint");
/// Toolbar: Export.
pub(crate) const EXPORT_SHOWN: CommandId = CommandId::new("breakpoints.export-shown");
/// Menu of a row: Export selected.
pub(crate) const EXPORT_SELECTED: CommandId = CommandId::new("breakpoints.export-selected");
/// Toolbar: Import.
pub(crate) const IMPORT: CommandId = CommandId::new("breakpoints.import");

/// The key context of the window, where the shortcuts for its rows work.
pub(crate) const BREAKPOINTS_KEY_CONTEXT: &str = "Breakpoints";

/// The name of the argument with a group.
pub(crate) const GROUP: &str = "group";

/// What a command for the selected rows says when it finds none.
pub(crate) const NOTHING_SELECTED: &str = "No breakpoint is selected.";

/// The inputs of [`SELECT_ROW`].
const ROW_PARAMETERS: &[CommandParameter] = &[
    FILE_PARAMETER,
    LINE_PARAMETER,
    CHARACTER_PARAMETER,
    GROUP_PARAMETER,
    text_parameter("selection", "What becomes of the rows selected before: only, toggle or range. It is only when this is left out."),
];

/// The inputs of [`SET_ENABLED`].
const SWITCH_PARAMETERS: &[CommandParameter] = &[
    FILE_PARAMETER,
    LINE_PARAMETER,
    CHARACTER_PARAMETER,
    GROUP_PARAMETER,
    text_parameter("on", "true to switch the breakpoint or all of the group on, false to switch it off. It has to be given."),
];

/// The inputs of [`GO_TO_SOURCE`].
const PLACE_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, CHARACTER_PARAMETER];

/// The input of [`TOGGLE_GROUP`].
const GROUP_PARAMETERS: &[CommandParameter] = &[GROUP_PARAMETER];

/// The input of [`ADD_TO_GROUP`].
const TARGET_PARAMETERS: &[CommandParameter] =
    &[text_parameter(GROUP, "The name of the group that the selected breakpoints are put into. An empty one takes them out of theirs. It has to be given.")];

/// The input of [`SEARCH`].
const SEARCH_PARAMETERS: &[CommandParameter] = &[text_parameter(
    "text",
    "The text that the rows shown have, whatever its capitals. With an empty one all are shown. It has to be given, also when empty.",
)];

/// The input of [`SET_DIALOG_TEXT`].
const DIALOG_TEXT_PARAMETERS: &[CommandParameter] =
    &[text_parameter("text", "What the text box of the open dialog holds then: the name of a group, or labels with commas between them. It has to be given.")];

/// The input of [`TOGGLE_DIALOG_LABEL`].
const DIALOG_LABEL_PARAMETERS: &[CommandParameter] = &[text_parameter(
    "label",
    "The label in the open dialog, whatever its capitals. A checked one is taken from the breakpoints then, and any other one is given to them. It has to be given.",
)];

/// The inputs of [`SORT`].
const SORT_PARAMETERS: &[CommandParameter] = &[
    text_parameter("column", "The column to sort by: name, labels, condition, hit-count or file. It stays as it is when this is left out."),
    text_parameter("direction", "up, down, or none for the order in which the breakpoints were set. It stays as it is when this is left out."),
];

/// The input of [`TOGGLE_COLUMN`].
const COLUMN_PARAMETERS: &[CommandParameter] = &[text_parameter(
    "column",
    "The column that is hidden if it is shown, and shown if it is hidden: labels, condition, hit-count or file. It has to be given.",
)];

/// The commands that do nothing yet.
const LATER_COMMANDS: [Command; 7] = [
    Command::new(UNDO, "Undo").with_icon("undo"),
    Command::new(REDO, "Redo").with_icon("redo"),
    in_window(GO_TO_DISASSEMBLY, "Go To Disassembly", "Alt+F9, A").with_icon("go-to-disassembly"),
    Command::new(SHOW_LATER_COLUMN, "Show Another Breakpoints Column"),
    Command::new(NEW_FUNCTION, "Function Breakpoint...").with_shortcut("Ctrl+K, B").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(NEW_DATA, "Data Breakpoint...").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(DEPEND_ON_BREAKPOINT, "Enable Group After Breakpoint").with_agent_access(AgentAccess::UNDECIDED),
];

/// Returns a parameter `name` with a text.
const fn text_parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// Returns a command whose shortcut works in the window alone, where it goes before that of any command that works everywhere.
const fn in_window(id: CommandId, label: &'static str, shortcut: &'static str) -> Command {
    Command::new(id, label).with_shortcut(shortcut).with_shortcut_context(BREAKPOINTS_KEY_CONTEXT).with_preferred_context(BREAKPOINTS_KEY_CONTEXT)
}

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_BREAKPOINTS, "Breakpoints").with_shortcut("Ctrl+D, B").with_icon("breakpoints-window")
}

/// Registers the commands that act on `view`, but those that change all rows and those that export and import. They open files in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_window_commands(app: &mut App, view: &Entity<BreakpointsView>, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    for command in LATER_COMMANDS {
        CommandDispatcher::register(app, command.not_implemented(), None)?;
    }
    register_row_commands(app, view)?;
    register_selected_commands(app, view)?;
    register_go_to_source(app, view, documents)?;
    register_view_commands(app, view)?;
    register_dialog_commands(app, view)
}

/// Returns a handler that does `work` on `view` with the arguments.
fn acting(
    view: &Entity<BreakpointsView>,
    work: impl Fn(&mut BreakpointsView, &CommandArguments, &mut Context<'_, BreakpointsView>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = view.clone();
    Rc::new(move |arguments, handler_app| acted_on.update(handler_app, |this, context| work(this, arguments, context)))
}

/// Enables the commands `ids` while `is_enabled` says so of `view`.
pub(crate) fn enable_when(app: &mut App, view: &Entity<BreakpointsView>, ids: &[CommandId], is_enabled: fn(&BreakpointsView, &App) -> bool) {
    for id in ids {
        let read = view.clone();
        CommandDispatcher::set_enablement(app, *id, Rc::new(move |asked_app| is_enabled(read.read(asked_app), asked_app)));
    }
}

/// Registers the commands for rows that their arguments name.
fn register_row_commands(app: &mut App, view: &Entity<BreakpointsView>) -> Result<(), CommandError> {
    let select = acting(view, |this, arguments, context| {
        let key = RowArgument::required(arguments, this, context)?.key(this)?;
        let name = arguments.get("selection").unwrap_or(SelectionChange::Only.name());
        let change = SelectionChange::from_name(name).ok_or_else(|| format!("selection must be only, toggle or range, not \"{name}\"."))?;
        this.select(key, change, context)
    });
    CommandDispatcher::register(app, Command::new(SELECT_ROW, "Select Breakpoint Row").with_parameters(ROW_PARAMETERS), Some(select))?;
    let select_all = acting(view, |this, _, context| {
        this.select_all(context);
        Ok(())
    });
    CommandDispatcher::register(app, in_window(SELECT_ALL, "Select All Breakpoints", "Ctrl+A"), Some(select_all))?;
    let toggle = acting(view, |this, arguments, context| {
        let group = this.group_named(argument(arguments, GROUP)?, context)?;
        this.toggle_group(&group, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_GROUP, "Collapse or Expand Breakpoint Group").with_parameters(GROUP_PARAMETERS), Some(toggle))?;
    let set_enabled = acting(view, |this, arguments, context| {
        let ids = RowArgument::required(arguments, this, context)?.breakpoints(this, context);
        let is_on = match argument(arguments, "on")? {
            "true" => true,
            "false" => false,
            other => return Err(format!("on must be true or false, not \"{other}\".")),
        };
        this.service().clone().update(context, |service, service_context| service.set_enabled(&ids, is_on, service_context));
        Ok(())
    });
    let command = Command::new(SET_ENABLED, "Enable or Disable Breakpoints").with_parameters(SWITCH_PARAMETERS).with_agent_access(SWITCHES_ON);
    CommandDispatcher::register(app, command, Some(set_enabled))?;
    let asked = view.clone();
    let needs = move |arguments: &CommandArguments, asked_app: &App| {
        let this = asked.read(asked_app);
        // What the command refuses needs nothing.
        let row = RowArgument::required(arguments, this, asked_app).ok().filter(|_| arguments.get("on") == Some("true"));
        Ok(row.map_or_default(|row| this.needed_to_switch_on(&row.breakpoints(this, asked_app), asked_app)))
    };
    CommandDispatcher::set_agent_needs(app, SET_ENABLED, Rc::new(needs));
    Ok(())
}

/// Registers the commands for the selected rows, which are disabled while none is selected.
fn register_selected_commands(app: &mut App, view: &Entity<BreakpointsView>) -> Result<(), CommandError> {
    let delete = acting(view, |this, _, context| this.delete_selected(context));
    let delete_command = in_window(DELETE, "Delete", "Alt+F9, D").with_more_shortcuts(&["Del"]).with_icon("delete-breakpoint");
    CommandDispatcher::register(app, delete_command, Some(delete))?;
    let switch = acting(view, |this, _, context| {
        let ids = this.selected_with_members(context);
        if ids.is_empty() {
            return Err(NOTHING_SELECTED.to_owned());
        }
        this.service().clone().update(context, |service, service_context| {
            let are_all_on = ids.iter().all(|id| service.get(*id).is_none_or(|listed| listed.breakpoint.is_enabled));
            service.set_enabled(&ids, !are_all_on, service_context);
        });
        Ok(())
    });
    let switch_command = in_window(SWITCH_SELECTED, "Enable or Disable Selected Breakpoints", "Space").with_agent_access(SWITCHES_ON);
    CommandDispatcher::register(app, switch_command, Some(switch))?;
    let shown = view.clone();
    // The command switches them off when all are on, and then none of them is off here.
    let needs = move |_: &CommandArguments, asked_app: &App| {
        let this = shown.read(asked_app);
        Ok(this.needed_to_switch_on(&this.selected_with_members(asked_app), asked_app))
    };
    CommandDispatcher::set_agent_needs(app, SWITCH_SELECTED, Rc::new(needs));
    let add_to_group = acting(view, |this, arguments, context| {
        let ids = this.selected_with_members(context);
        if ids.is_empty() {
            return Err(NOTHING_SELECTED.to_owned());
        }
        this.put_into_group(&ids, argument(arguments, GROUP)?, context)
    });
    CommandDispatcher::register(app, Command::new(ADD_TO_GROUP, "Add to Breakpoint Group").with_parameters(TARGET_PARAMETERS), Some(add_to_group))?;
    let dialogs = [
        (Command::new(ADD_TO_NEW_GROUP, "New breakpoint group..."), WordsPurpose::NewGroup),
        (in_window(EDIT_LABELS, "Edit labels...", "Alt+F9, L"), WordsPurpose::Labels),
    ];
    for (command, purpose) in dialogs {
        let asked = view.clone();
        let open: CommandHandler = Rc::new(move |_, handler_app| {
            let ids = asked.read(handler_app).selected_with_members(handler_app);
            if ids.is_empty() { Err(NOTHING_SELECTED.to_owned()) } else { open_words_dialog(&asked, purpose, ids, handler_app) }
        });
        CommandDispatcher::register(app, command, Some(open))?;
    }
    enable_when(app, view, &[DELETE], |this, asked_app| !this.selected(asked_app).is_empty());
    enable_when(app, view, &[SWITCH_SELECTED, ADD_TO_GROUP, ADD_TO_NEW_GROUP, EDIT_LABELS], |this, asked_app| {
        !this.selected_with_members(asked_app).is_empty()
    });
    Ok(())
}

/// Registers the command that shows the statement of a breakpoint in the editor (BREAKPOINT-042).
fn register_go_to_source(app: &mut App, view: &Entity<BreakpointsView>, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let (asked, opened_in) = (view.clone(), documents.clone());
    let go: CommandHandler = Rc::new(move |arguments, handler_app| {
        let this = asked.read(handler_app);
        let id = match RowArgument::of(arguments, this, handler_app)? {
            Some(RowArgument::Breakpoint(id)) => Some(id),
            Some(RowArgument::Group(_)) => return Err("A group has no source code.".to_owned()),
            None => this.current_breakpoint(handler_app),
        };
        let listed = id.and_then(|id| this.service().read(handler_app).get(id)).ok_or(NOTHING_SELECTED)?;
        let (path, start) = (listed.breakpoint.path.clone(), listed.breakpoint.statement.start);
        open_source(&opened_in, &path, start, handler_app)
    });
    let command = in_window(GO_TO_SOURCE, "Go To Source Code", "Alt+F9, S").with_icon("go-to-source-code").with_parameters(PLACE_PARAMETERS);
    CommandDispatcher::register(app, command, Some(go))?;
    enable_when(app, view, &[GO_TO_SOURCE], |this, asked_app| this.current_breakpoint(asked_app).is_some());
    Ok(())
}

/// Registers the commands that decide which rows are shown, in which order, and with which columns.
fn register_view_commands(app: &mut App, view: &Entity<BreakpointsView>) -> Result<(), CommandError> {
    let search = acting(view, |this, arguments, context| {
        this.search(argument(arguments, "text")?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SEARCH, "Search Breakpoints").with_parameters(SEARCH_PARAMETERS), Some(search))?;
    let focus = acting(view, |this, _, context| {
        this.focus_search(context);
        Ok(())
    });
    CommandDispatcher::register(app, in_window(FOCUS_SEARCH, "Go To Search of Breakpoints", "Ctrl+E"), Some(focus))?;
    let sort = acting(view, |this, arguments, context| {
        let sorting = sorting_of(arguments, this.view().sorting)?;
        this.sort(sorting, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SORT, "Sort Breakpoints").with_parameters(SORT_PARAMETERS), Some(sort))?;
    for (id, label, menu) in [(OPEN_NEW_MENU, "New", OpenMenu::New), (OPEN_COLUMNS_MENU, "Show Columns", OpenMenu::Columns)] {
        let open = acting(view, move |this, _, context| {
            let is_open = this.open_menu() == Some(menu);
            this.set_open_menu((!is_open).then_some(menu), context);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(id, label), Some(open))?;
    }
    let toggle: CommandHandler = Rc::new(|arguments, handler_app| {
        let column = BreakpointColumn::from_argument(argument(arguments, "column")?)?;
        let arrangement = column.toggled_in(SettingsRegistry::get(handler_app, &COLUMNS_SETTING))?;
        SettingsRegistry::set(handler_app, &COLUMNS_SETTING, arrangement);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_COLUMN, "Show or Hide Breakpoints Column").with_parameters(COLUMN_PARAMETERS), Some(toggle))?;
    register_column_commands(app, arranged_columns(), |_| {})
}

/// Registers the commands of the dialogs, and the one that opens the dialog for an empty group (BREAKPOINT-067, BREAKPOINT-069).
fn register_dialog_commands(app: &mut App, view: &Entity<BreakpointsView>) -> Result<(), CommandError> {
    let asked = view.clone();
    let open: CommandHandler = Rc::new(move |_, handler_app| open_words_dialog(&asked, WordsPurpose::NewGroup, Vec::new(), handler_app));
    CommandDispatcher::register(app, in_window(NEW_GROUP, "Breakpoint group...", "Ctrl+G"), Some(open))?;
    let set_text = acting(view, |this, arguments, context| this.set_dialog_text(argument(arguments, "text")?, context));
    let text_command = Command::new(SET_DIALOG_TEXT, "Set Text of Breakpoints Dialog").with_parameters(DIALOG_TEXT_PARAMETERS);
    CommandDispatcher::register(app, text_command, Some(set_text))?;
    let add_label = acting(view, |this, _, context| this.add_dialog_label(context));
    CommandDispatcher::register(app, Command::new(ADD_DIALOG_LABEL, "Add Label in Breakpoints Dialog"), Some(add_label))?;
    enable_when(app, view, &[ADD_DIALOG_LABEL], |this, asked_app| this.form(asked_app).is_some_and(WordsForm::can_add_label));
    let toggle_label = acting(view, |this, arguments, context| this.toggle_dialog_label(argument(arguments, "label")?, context));
    let toggle_command = Command::new(TOGGLE_DIALOG_LABEL, "Check or Uncheck Label in Breakpoints Dialog").with_parameters(DIALOG_LABEL_PARAMETERS);
    CommandDispatcher::register(app, toggle_command, Some(toggle_label))?;
    let confirm = acting(view, |this, _, context| this.confirm_dialog(context));
    CommandDispatcher::register(app, Command::new(CONFIRM_DIALOG, "OK in Breakpoints Dialog"), Some(confirm))?;
    let cancel = acting(view, |this, _, context| this.close_dialog(context));
    CommandDispatcher::register(app, Command::new(CANCEL_DIALOG, "Cancel Breakpoints Dialog"), Some(cancel))?;
    Ok(())
}

/// Returns the sorting that `arguments` ask for while the list is sorted by `current`.
///
/// # Errors
///
/// Returns that there is no such column or direction, or that nothing is given to sort by.
fn sorting_of(arguments: &CommandArguments, current: Option<ColumnSorting>) -> Result<Option<ColumnSorting>, String> {
    let column = arguments.get("column").map(BreakpointColumn::from_argument).transpose()?.map(BreakpointColumn::id);
    let direction = match arguments.get("direction") {
        Some("none") => return Ok(None),
        Some(name) => Some(SortDirection::from_name(name).ok_or_else(|| format!("direction must be up, down or none, not \"{name}\"."))?),
        None => None,
    };
    if column.is_none() && direction.is_none() {
        return Err("Give a column, a direction or both.".to_owned());
    }
    let column = column.or_else(|| current.map(|sorting| sorting.column)).ok_or("The list is not sorted: give the column to sort by.")?;
    let direction = direction.or_else(|| current.map(|sorting| sorting.direction)).unwrap_or(SortDirection::Up);
    Ok(Some(ColumnSorting { column, direction }))
}

/// Returns the value of the argument `name`.
///
/// # Errors
///
/// Returns that it is missing.
pub(crate) fn argument<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))
}
