//! The commands of the window and its context menu (DEBUGRUN-064, DEBUGRUN-069). All of them work without a window. None of their arguments is declared as
//! required: a command that misses one refuses with its own message, so that a tool which an agent calls without it answers as the command does.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandHandler, SettingsRegistry, register_column_commands};

use crate::{
    exception_choices::ExceptionChoice,
    exception_column::{COLUMNS_SETTING, ExceptionColumn, arranged_columns, with_toggled_column},
    exception_settings_service::ExceptionSettingsService,
    exception_target::ExceptionTarget,
};

/// Debug > Windows > Exception Settings: shows the window.
pub(crate) const SHOW_EXCEPTION_SETTINGS: CommandId = CommandId::new("view.exception-settings");
/// Checks or unchecks a type or a group (DEBUGRUN-065).
pub(crate) const SET_BREAK: CommandId = CommandId::new("debug.set-exception-break");
/// Switches Continue When Unhandled in User Code for a type or a group (DEBUGRUN-067).
const SET_CONTINUE: CommandId = CommandId::new("debug.set-exception-continue");
/// Adds a type (DEBUGRUN-066).
pub(crate) const ADD_EXCEPTION: CommandId = CommandId::new("debug.add-exception");
/// Deletes a type (DEBUGRUN-066).
const DELETE_EXCEPTION: CommandId = CommandId::new("debug.delete-exception");
/// Toolbar and context menu: Restore Defaults (DEBUGRUN-066).
pub(crate) const RESTORE_DEFAULTS: CommandId = CommandId::new("debug.restore-exception-defaults");
/// Selects a row.
pub(crate) const SELECT_ROW: CommandId = CommandId::new("exception-settings.select-row");
/// Expands or collapses a group.
pub(crate) const TOGGLE_GROUP: CommandId = CommandId::new("exception-settings.toggle-group");
/// Toolbar: the search box.
pub(crate) const SEARCH: CommandId = CommandId::new("exception-settings.search");
/// Toolbar: shows only what is checked.
pub(crate) const SHOW_ONLY_ENABLED: CommandId = CommandId::new("exception-settings.show-only-enabled");
/// Toolbar and context menu: Add, which opens the line for the name.
pub(crate) const ADD: CommandId = CommandId::new("exception-settings.add");
/// Toolbar and context menu: Delete, for the selected type.
pub(crate) const DELETE: CommandId = CommandId::new("exception-settings.delete");
/// Toolbar and context menu: Edit Conditions, which the debugger does not have (DEBUGRUN-065).
pub(crate) const EDIT_CONDITIONS: CommandId = CommandId::new("exception-settings.edit-conditions");
/// Context menu: Continue When Unhandled in User Code, for the selected row.
const CONTINUE_WHEN_UNHANDLED: CommandId = CommandId::new("exception-settings.continue-when-unhandled");
/// Context menu: shows or hides a column.
const TOGGLE_COLUMN: CommandId = CommandId::new("exception-settings.toggle-column");

/// The key context of the window, where the shortcuts for its rows work.
pub(crate) const EXCEPTION_SETTINGS_KEY_CONTEXT: &str = "ExceptionSettings";

/// What the context menu and the column Additional Actions say of a type at which the program goes on (DEBUGRUN-067).
pub(crate) const CONTINUE_LABEL: &str = "Continue When Unhandled in User Code";

/// The argument that names a type.
const TYPE_PARAMETER: CommandParameter = CommandParameter {
    name: "type",
    description: "The full name of an exception type in the list, as the state debug.exception-settings has it, or * for all types that are not in the list. Either this or group is given.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// The argument that names a group.
const GROUP_PARAMETER: CommandParameter = CommandParameter {
    name: "group",
    description: "The group, as the state debug.exception-settings calls it, such as dotnet.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// The inputs of the commands that switch something for a type or a group.
const SWITCH_PARAMETERS: &[CommandParameter] = &[
    TYPE_PARAMETER,
    GROUP_PARAMETER,
    CommandParameter {
        name: "on",
        description: "true to switch it on for the type or for all of the group, false to switch it off. It has to be given.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The inputs of [`SELECT_ROW`].
const ROW_PARAMETERS: &[CommandParameter] = &[TYPE_PARAMETER, GROUP_PARAMETER];

/// The input of [`TOGGLE_GROUP`].
const GROUP_PARAMETERS: &[CommandParameter] = &[GROUP_PARAMETER];

/// The input of [`ADD_EXCEPTION`].
const NEW_TYPE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "type",
    description: "The full name of the exception type with its namespace, such as Shop.App.CartException. Whether it exists is not checked. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`DELETE_EXCEPTION`].
const LISTED_TYPE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "type",
    description: "The full name of an exception type in the list, as the state debug.exception-settings has it. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`SEARCH`].
const TEXT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "The text that the names of the shown types have, whatever its capitals. With an empty one all are shown. It has to be given, also when it is empty.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`TOGGLE_COLUMN`].
const COLUMN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The column that is hidden if it is shown, and shown if it is hidden: additional-actions. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_EXCEPTION_SETTINGS, "Exception Settings").with_icon("exception-settings").with_shortcut("Ctrl+Alt+E")
}

/// Registers the commands of the window but the one that shows it. They act on `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_commands(app: &mut App, service: &Entity<ExceptionSettingsService>) -> Result<(), CommandError> {
    register_choice_commands(app, service)?;
    register_row_commands(app, service)?;
    register_selected_commands(app, service)?;
    let toggle: CommandHandler = Rc::new(|arguments, handler_app| {
        let arrangement = with_toggled_column(SettingsRegistry::get(handler_app, &COLUMNS_SETTING), argument(arguments, "column")?)?;
        SettingsRegistry::set(handler_app, &COLUMNS_SETTING, arrangement);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_COLUMN, "Show or Hide Exception Settings Column").with_parameters(COLUMN_PARAMETERS), Some(toggle))?;
    register_column_commands(app, arranged_columns(), |_| {})
}

/// Returns a handler that does `work` on `service` with the arguments.
fn acting(
    service: &Entity<ExceptionSettingsService>,
    work: impl Fn(&mut ExceptionSettingsService, &CommandArguments, &mut Context<'_, ExceptionSettingsService>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments, handler_app| acted_on.update(handler_app, |this, context| work(this, arguments, context)))
}

/// Registers the commands that change at which exceptions programs pause (DEBUGRUN-065 to DEBUGRUN-067).
fn register_choice_commands(app: &mut App, service: &Entity<ExceptionSettingsService>) -> Result<(), CommandError> {
    let switches = [(SET_BREAK, "Set Break When Thrown", ExceptionChoice::Break), (SET_CONTINUE, "Set Continue When Unhandled", ExceptionChoice::Continue)];
    for (id, label, choice) in switches {
        let set = acting(service, move |this, arguments, context| {
            let target = target(this, arguments)?;
            let is_on = match argument(arguments, "on")? {
                "true" => true,
                "false" => false,
                other => return Err(format!("on must be true or false, not \"{other}\".")),
            };
            this.choose(&target, choice, is_on, context);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(id, label).with_parameters(SWITCH_PARAMETERS), Some(set))?;
    }
    let add = acting(service, |this, arguments, context| this.add(argument(arguments, "type")?, context));
    CommandDispatcher::register(app, Command::new(ADD_EXCEPTION, "Add Exception Type").with_parameters(NEW_TYPE_PARAMETERS), Some(add))?;
    let delete = acting(service, |this, arguments, context| {
        let target = this.type_named(argument(arguments, "type")?)?;
        this.delete(&target, context)
    });
    CommandDispatcher::register(app, Command::new(DELETE_EXCEPTION, "Delete Exception Type").with_parameters(LISTED_TYPE_PARAMETERS), Some(delete))?;
    let restore = acting(service, |this, _, context| {
        this.restore_defaults(context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(RESTORE_DEFAULTS, "Restore Defaults").with_icon("restore-defaults"), Some(restore))
}

/// Registers the commands that decide which rows are shown and which one is selected (DEBUGRUN-064).
fn register_row_commands(app: &mut App, service: &Entity<ExceptionSettingsService>) -> Result<(), CommandError> {
    let select = acting(service, |this, arguments, context| {
        let target = target(this, arguments)?;
        this.select_target(&target, context)
    });
    CommandDispatcher::register(app, Command::new(SELECT_ROW, "Select Exception").with_parameters(ROW_PARAMETERS), Some(select))?;
    let toggle = acting(service, |this, arguments, context| {
        this.toggle_group(ExceptionSettingsService::group_named(argument(arguments, "group")?)?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_GROUP, "Collapse or Expand Group of Exceptions").with_parameters(GROUP_PARAMETERS), Some(toggle))?;
    let search = acting(service, |this, arguments, context| {
        this.search(argument(arguments, "text")?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SEARCH, "Search Exception Settings").with_parameters(TEXT_PARAMETERS), Some(search))?;
    let show_only_enabled = acting(service, |this, _, context| {
        this.toggle_only_enabled(context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SHOW_ONLY_ENABLED, "Show Only Checked Exceptions").with_icon("column-filter"), Some(show_only_enabled))
}

/// Registers the commands for the selected row, which are disabled while none is selected (DEBUGRUN-064).
fn register_selected_commands(app: &mut App, service: &Entity<ExceptionSettingsService>) -> Result<(), CommandError> {
    let add = acting(service, |this, _, context| {
        this.toggle_name_line(context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(ADD, "Add").with_icon("stage"), Some(add))?;
    let delete = acting(service, |this, _, context| {
        let target = this.selected_target().cloned().ok_or_else(|| "No exception is selected.".to_owned())?;
        this.delete(&target, context)
    });
    let delete_command = Command::new(DELETE, "Delete").with_shortcut("Del").with_shortcut_context(EXCEPTION_SETTINGS_KEY_CONTEXT).with_icon("remove-circled");
    CommandDispatcher::register(app, delete_command, Some(delete))?;
    CommandDispatcher::register(app, Command::new(EDIT_CONDITIONS, "Edit Conditions...").with_icon("pencil").not_implemented(), None)?;
    let toggle_continue = acting(service, |this, _, context| {
        let target = this.selected_target().cloned().ok_or_else(|| "No exception is selected.".to_owned())?;
        let is_on = this.flags_of(&target).is_some_and(|flags| flags.continues);
        this.choose(&target, ExceptionChoice::Continue, !is_on, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CONTINUE_WHEN_UNHANDLED, CONTINUE_LABEL), Some(toggle_continue))?;
    let enablements: [(CommandId, IsEnabled); 4] = [
        (ADD, |this| this.is_name_line_open() || this.selected().is_some()),
        (DELETE, |this| matches!(this.selected_target(), Some(ExceptionTarget::Type(..)))),
        (EDIT_CONDITIONS, |this| this.selected().is_some()),
        (CONTINUE_WHEN_UNHANDLED, |this| this.selected().is_some()),
    ];
    for (id, is_enabled) in enablements {
        let read = service.clone();
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| is_enabled(read.read(enabled_app))));
    }
    Ok(())
}

/// Tells whether a command can run now, by what the service has.
type IsEnabled = fn(&ExceptionSettingsService) -> bool;

/// Returns the context menu of a row, of a heading and of the empty part of the list, as it is now (DEBUGRUN-064).
pub(crate) fn context_menu(service: &ExceptionSettingsService, app: &App) -> Vec<MenuItem> {
    let is_continuing = service.selected().and_then(|key| service.rows().row_of(key)).is_some_and(|row| row.continues);
    let actions = ExceptionColumn::Actions;
    let is_shown = !SettingsRegistry::get(app, &COLUMNS_SETTING).is_still_hidden(actions.id());
    let column_row = MenuCommandRow::new(TOGGLE_COLUMN).with_argument("column", actions.id()).with_label(actions.heading());
    vec![
        MenuItem::Command(ADD),
        MenuItem::Command(DELETE),
        MenuItem::Command(EDIT_CONDITIONS),
        MenuItem::Command(RESTORE_DEFAULTS),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(CONTINUE_WHEN_UNHANDLED).with_check_mark(is_continuing)),
        MenuItem::Separator,
        MenuItem::Submenu { label: "Show Columns", items: vec![MenuItem::CommandRow(column_row.with_check_mark(is_shown))] },
    ]
}

/// Returns the exceptions that the arguments `type` or `group` name.
///
/// # Errors
///
/// Returns that none or both are given, or that there is no such type or group.
fn target(service: &ExceptionSettingsService, arguments: &CommandArguments) -> Result<ExceptionTarget, String> {
    match (arguments.get("type"), arguments.get("group")) {
        (Some(_), Some(_)) => Err("Either type or group is given, not both.".to_owned()),
        (Some(name), None) => service.type_named(name),
        (None, Some(id)) => ExceptionSettingsService::group_named(id).map(ExceptionTarget::Group),
        (None, None) => Err("The argument type is missing.".to_owned()),
    }
}

/// Returns the value of the argument `name`.
///
/// # Errors
///
/// Returns that it is missing.
pub(crate) fn argument<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))
}
