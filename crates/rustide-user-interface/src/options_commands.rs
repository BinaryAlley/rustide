//! The commands of the options window, and the states that show it and every setting (OPTIONS-080 to OPTIONS-085).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{CommandDispatcher, CommandHandler, SettingsRegistry, StateRegistry, options_window::OptionsWindow};

/// Tools > Options...: opens the options window, at the page in its argument `page` if it has one (OPTIONS-001, OPTIONS-002).
pub const SHOW_OPTIONS: CommandId = CommandId::new("tools.options");

/// Selects an entry of the tree.
pub(crate) const SELECT_PAGE: CommandId = CommandId::new("options.select-page");

/// Expands an entry of the tree.
pub(crate) const EXPAND_SECTION: CommandId = CommandId::new("options.expand-section");

/// Collapses an entry of the tree.
pub(crate) const COLLAPSE_SECTION: CommandId = CommandId::new("options.collapse-section");

/// Searches the options. It does nothing yet (OPTIONS-060).
pub(crate) const SEARCH_OPTIONS: CommandId = CommandId::new("options.search");

/// Changes a control of the page that is shown.
pub(crate) const SET_VALUE: CommandId = CommandId::new("options.set-value");

/// Keeps the changes and closes the window, as OK does.
pub(crate) const ACCEPT_OPTIONS: CommandId = CommandId::new("options.accept");

/// Drops the changes and closes the window, as Cancel does.
pub(crate) const CANCEL_OPTIONS: CommandId = CommandId::new("options.cancel");

/// Why no agent can run any of these commands (OPTIONS-080).
const USER_ONLY: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can use the Options window." };

/// The input of [`SHOW_OPTIONS`].
const SHOW_PARAMETERS: &[CommandParameter] =
    &[text_parameter("page", "The id of the page to open the window at, as the state options.window shows them. Without it the last page is shown.", false)];

/// The input of [`SELECT_PAGE`].
const SELECT_PARAMETERS: &[CommandParameter] =
    &[text_parameter("page", "The id of the section, group or page to select, as the state options.window shows them.", true)];

/// The input of [`EXPAND_SECTION`] and [`COLLAPSE_SECTION`].
const SECTION_PARAMETERS: &[CommandParameter] = &[text_parameter("section", "The id of the section or group, as the state options.window shows them.", true)];

/// The input of [`SEARCH_OPTIONS`].
const SEARCH_PARAMETERS: &[CommandParameter] = &[text_parameter("text", "The words to search for.", true)];

/// The inputs of [`SET_VALUE`].
const VALUE_PARAMETERS: &[CommandParameter] = &[
    text_parameter("setting", "The name of a setting on the page that is shown, as the state options.window shows them.", true),
    text_parameter("value", "The new value: true or false for a check box, the text of a box for a number, or the value of an entry of a list.", true),
];

/// Registers the commands of the options window and the states `options.window` and `options.settings`, and makes the window follow the settings that change
/// while it is open. The shell does this with its other commands, before any feature registers its pages.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or states is already registered.
pub(crate) fn register_options_commands(app: &mut App) -> Result<(), CommandError> {
    // A setting that changes elsewhere can disable a box of the window, like a choice in the window (OPTIONS-043, OPTIONS-054).
    app.observe_global::<SettingsRegistry>(OptionsWindow::drop_input_of_disabled_boxes).detach();
    let show: CommandHandler = Rc::new(|arguments, handler_app| OptionsWindow::open(handler_app, arguments.get("page")));
    let select: CommandHandler = Rc::new(|arguments, handler_app| OptionsWindow::select(handler_app, arguments.get("page").unwrap_or_default()));
    let expand = |is_expanded: bool| -> CommandHandler {
        Rc::new(move |arguments, handler_app| OptionsWindow::set_expanded(handler_app, arguments.get("section").unwrap_or_default(), is_expanded))
    };
    let set_value: CommandHandler = Rc::new(|arguments, handler_app| {
        OptionsWindow::set_value(handler_app, arguments.get("setting").unwrap_or_default(), arguments.get("value").unwrap_or_default())
    });
    let accept: CommandHandler = Rc::new(|_, handler_app| OptionsWindow::accept(handler_app));
    let cancel: CommandHandler = Rc::new(|_, handler_app| OptionsWindow::cancel(handler_app));
    let commands = [
        (Command::new(SHOW_OPTIONS, "Options...").with_icon("gear").with_parameters(SHOW_PARAMETERS), Some(show)),
        (Command::new(SELECT_PAGE, "Select Options Page").with_parameters(SELECT_PARAMETERS), Some(select)),
        (Command::new(EXPAND_SECTION, "Expand Options Section").with_parameters(SECTION_PARAMETERS), Some(expand(true))),
        (Command::new(COLLAPSE_SECTION, "Collapse Options Section").with_parameters(SECTION_PARAMETERS), Some(expand(false))),
        (Command::new(SET_VALUE, "Set Option").with_parameters(VALUE_PARAMETERS), Some(set_value)),
        (Command::new(ACCEPT_OPTIONS, "Accept Options"), Some(accept)),
        (Command::new(CANCEL_OPTIONS, "Cancel Options"), Some(cancel)),
    ];
    for (command, handler) in commands {
        CommandDispatcher::register(app, command.with_agent_access(USER_ONLY), handler)?;
    }
    let search = Command::new(SEARCH_OPTIONS, "Search Options").with_parameters(SEARCH_PARAMETERS).with_agent_access(USER_ONLY);
    CommandDispatcher::register_placeholder(app, search)?;
    StateRegistry::register(
        app,
        "options.window",
        "The Options window, which only the user can use: the selected entry, the page that is shown, its tree from top to bottom, and what is on the page with the values that the user has chosen and not confirmed yet. Null while the window is closed.",
        Rc::new(OptionsWindow::state),
    )
    .and_then(|()| {
        StateRegistry::register(
            app,
            "options.settings",
            "Every setting of Rustide: its name, the page of the Options window it is on and what it is called there, its value, its default, what it allows, whether a change needs a restart, and whether only the user may change it.",
            Rc::new(OptionsWindow::settings_state),
        )
    })
    .map_err(|id| CommandError::DuplicateId { id: CommandId::new(id) })
}

/// Returns a parameter that is a text, called `name` and described by `description`.
const fn text_parameter(name: &'static str, description: &'static str, is_required: bool) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required }
}
