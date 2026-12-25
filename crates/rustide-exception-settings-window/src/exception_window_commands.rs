//! The commands of the window at an exception (DEBUGRUN-127). All of them work without a window of Rustide.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, CommandHandler, READ_PROGRAM_OUTPUT, RUN_PROGRAMS};

use crate::{exception_window::ExceptionWindow, window_commands::argument};

/// The red mark: opens the window.
pub(crate) const SHOW_WINDOW: CommandId = CommandId::new("exception-window.show");
/// Esc and the cross: closes it.
pub(crate) const CLOSE_WINDOW: CommandId = CommandId::new("exception-window.close");
/// The pin.
pub(crate) const TOGGLE_PIN: CommandId = CommandId::new("exception-window.toggle-pin");
/// The links to the parts of a long text.
pub(crate) const SHOW_PART: CommandId = CommandId::new("exception-window.show-part");
/// Copy Details.
pub(crate) const COPY_DETAILS: CommandId = CommandId::new("exception-window.copy-details");
/// View Details, which needs a window that Rustide does not have (VARIABLES-040).
pub(crate) const VIEW_DETAILS: CommandId = CommandId::new("exception-window.view-details");
/// The corner.
pub(crate) const SET_SIZE: CommandId = CommandId::new("exception-window.set-size");
/// The heading of the part with the settings.
pub(crate) const TOGGLE_SETTINGS: CommandId = CommandId::new("exception-window.toggle-settings");
/// The check box of the type (DEBUGRUN-062).
pub(crate) const TOGGLE_BREAK: CommandId = CommandId::new("exception-window.toggle-break-when-thrown");
/// The check box of the module, by which the debugger cannot limit a pause (DEBUGRUN-062).
pub(crate) const TOGGLE_MODULE: CommandId = CommandId::new("exception-window.toggle-module");

/// The key context that the text has while the window is open.
pub(crate) const EXCEPTION_WINDOW_KEY_CONTEXT: &str = "ExceptionWindow";

/// What an agent needs for a command that gives away what the program holds.
const READS_PROGRAM: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]);

/// What an agent needs for a command that also runs code of the program.
const RUNS_AND_READS_PROGRAM: AgentAccess =
    AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]);

/// The input of [`SHOW_PART`].
const PART_PARAMETERS: &[CommandParameter] = &[parameter("part", "The number of the part of the text; the first is 1. It has to be given.")];

/// The inputs of [`SET_SIZE`].
const SIZE_PARAMETERS: &[CommandParameter] = &[
    parameter("width", "The width of the window in pixels. It has to be given."),
    parameter("height", "The height of the window in pixels. It has to be given."),
];

/// What a command does with the window.
type WindowWork = fn(&mut ExceptionWindow, &CommandArguments, &mut Context<'_, ExceptionWindow>) -> Result<(), String>;

/// Returns the input `name`. It is not declared as required, as all inputs of this crate, so that the command itself says what is missing.
const fn parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// Registers the commands. They act on `window`, and are enabled while the program is paused at an exception.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_window_commands(app: &mut App, window: &Entity<ExceptionWindow>) -> Result<(), CommandError> {
    let close = Command::new(CLOSE_WINDOW, "Close Exception Window").with_shortcut("Esc").with_shortcut_context(EXCEPTION_WINDOW_KEY_CONTEXT);
    let commands: [(Command, Option<WindowWork>); 10] = [
        (Command::new(SHOW_WINDOW, "Show Exception"), Some(|this, _, context| this.show(context))),
        (close.with_icon("close"), Some(|this, _, context| this.close(context))),
        (Command::new(TOGGLE_PIN, "Pin Exception Window").with_icon("pin"), Some(|this, _, context| this.toggle_pin(context))),
        (
            Command::new(SHOW_PART, "Show Part of Exception").with_parameters(PART_PARAMETERS).with_agent_access(READS_PROGRAM),
            Some(|this, arguments, context| this.show_part(argument(arguments, "part")?, context)),
        ),
        (Command::new(COPY_DETAILS, "Copy Details").with_agent_access(READS_PROGRAM), Some(|this, _, context| this.copy_details(context))),
        (Command::new(VIEW_DETAILS, "View Details").with_agent_access(RUNS_AND_READS_PROGRAM).not_implemented(), None),
        (
            Command::new(SET_SIZE, "Resize Exception Window").with_parameters(SIZE_PARAMETERS),
            Some(|this, arguments, context| this.set_size(argument(arguments, "width")?, argument(arguments, "height")?, context)),
        ),
        (
            // Only an exception with a type has settings, so whether this works tells whether the debugger told the type.
            Command::new(TOGGLE_SETTINGS, "Show or Hide Settings of Exception").with_agent_access(READS_PROGRAM),
            Some(|this, _, context| this.toggle_settings(context)),
        ),
        (
            Command::new(TOGGLE_BREAK, "Break When This Exception Type Is Thrown").with_agent_access(READS_PROGRAM),
            Some(|this, _, context| this.toggle_break_when_thrown(context)),
        ),
        (Command::new(TOGGLE_MODULE, "Except When Thrown From Module").not_implemented(), None),
    ];
    for (command, work) in commands {
        let id = command.id;
        let handler = work.map(|act| {
            let acted_on = window.clone();
            let run: CommandHandler = Rc::new(move |arguments, handler_app| acted_on.update(handler_app, |this, context| act(this, arguments, context)));
            run
        });
        CommandDispatcher::register(app, command, handler)?;
        let read = window.clone();
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| read.read(enabled_app).shown().is_some()));
    }
    Ok(())
}
