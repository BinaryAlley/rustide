//! The commands of the Output window that need no window (OUTPUT-061).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{
    CommandDispatcher, CommandHandler, DocumentWell, FileAccess, NavigationService, OutputReading, OutputService, StatusMessage, message_place::open_at_place,
    single_line, tool_window_in_use::ToolWindowInUse,
};

/// Chooses which output the Output window shows (OUTPUT-002).
pub const SELECT_OUTPUT: CommandId = CommandId::new("output.select-source");
/// Goes to the place that a message of the chosen output names: a double-click on its line (OUTPUT-050, OUTPUT-056).
pub const GO_TO_MESSAGE: CommandId = CommandId::new("output.go-to-message");

/// Copies the selected text of the chosen output: Ctrl+C in the window, and Edit > Copy while it is in use (OUTPUT-030).
pub const COPY_OUTPUT: CommandId = CommandId::new("output.copy");
/// Selects the whole text of the chosen output: Ctrl+A in the window, and Edit > Select All while it is in use (OUTPUT-030).
pub const SELECT_ALL_OUTPUT: CommandId = CommandId::new("output.select-all");

/// The key context of the Output window, where the shortcuts for its text work.
pub const OUTPUT_KEY_CONTEXT: &str = "OutputWindow";

/// The input of the command that chooses an output.
const NAME_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "name",
    description: "The name of an output, as the state output.text lists them under outputs.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of the command that goes to a message's place.
const LINE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "line",
    description: "The position of the message's line in the chosen output, counted from 0, as the state output.text counts its lines. Without it, it is the line of the caret.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// Registers the commands of the outputs. Places are opened in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is already registered.
pub(crate) fn register_output_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let select: CommandHandler = Rc::new(|arguments, handler_app| OutputService::select(handler_app, arguments.get("name").unwrap_or_default()));
    CommandDispatcher::register(app, Command::new(SELECT_OUTPUT, "Show Output From").with_parameters(NAME_PARAMETERS), Some(select))?;
    CommandDispatcher::set_enablement(app, SELECT_OUTPUT, Rc::new(OutputService::has_outputs));
    let place_documents = documents.clone();
    let go_to_message: CommandHandler = Rc::new(move |arguments, handler_app| {
        OutputService::check_chosen(handler_app)?;
        // Opening the place can choose another output, so what the reason needs is known before.
        let of_output = OutputService::guarded(handler_app, ());
        let outcome = go_to_message(arguments.get("line"), &place_documents, handler_app);
        outcome.map_err(|reason| CommandDispatcher::reason_for(handler_app, of_output.with_value(reason)))
    });
    let go_to_message_command = Command::new(GO_TO_MESSAGE, "Find Message in Code").with_parameters(LINE_PARAMETERS).with_icon("find-message-in-code");
    CommandDispatcher::register(app, go_to_message_command, Some(go_to_message))?;
    CommandDispatcher::set_enablement(app, GO_TO_MESSAGE, Rc::new(OutputService::is_caret_on_place));
    let in_the_window = |command: Command| command.with_shortcut_context(OUTPUT_KEY_CONTEXT);
    let copy: CommandHandler = Rc::new(|_, handler_app| OutputService::copy(handler_app));
    CommandDispatcher::register(app, in_the_window(Command::new(COPY_OUTPUT, "Copy").with_shortcut("Ctrl+C").with_icon("copy")), Some(copy))?;
    CommandDispatcher::set_enablement(app, COPY_OUTPUT, Rc::new(OutputService::has_selection));
    let select_all: CommandHandler = Rc::new(|_, handler_app| {
        OutputService::global(handler_app).update(handler_app, |service, context| service.change_reading(OutputReading::select_all, context));
        Ok(())
    });
    CommandDispatcher::register(app, in_the_window(Command::new(SELECT_ALL_OUTPUT, "Select All").with_shortcut("Ctrl+A")), Some(select_all))
}

/// Opens the place that the message in the line `line` of the chosen output names, or that of the caret's line without one, marks the line, and shows the
/// message in the status bar (OUTPUT-050, OUTPUT-053, OUTPUT-056).
///
/// # Errors
///
/// Returns why nothing was opened, which can tell something of the output.
fn go_to_message(line: Option<&str>, documents: &Entity<DocumentWell>, app: &mut App) -> Result<(), String> {
    let index = match line {
        Some(text) => text.parse::<usize>().map_err(|_| format!("line must be a whole number from 0, not \"{text}\""))?,
        None => OutputService::caret_line(app).ok_or_else(|| "The output has no lines.".to_owned())?,
    };
    let message = OutputService::placed_message(app, index).ok_or_else(|| format!("Line {index} of the output names no place in a file."))?;
    if line.is_none()
        && let Some(tool_window) = ToolWindowInUse::current(app)
    {
        // The place that the user leaves is the window with the caret on this line (BUILDBASE-005).
        NavigationService::record_tool_window_activation(app, tool_window);
    }
    // What the message says can be words of its file (OUTPUT-063).
    let of_file = FileAccess::needs_of_listed_text(app, &message.place.path);
    let summary = message.summary.as_deref().map(|text| OutputService::guarded(app, single_line(text).to_string()).also_needing(of_file));
    let position = message.place.position();
    open_at_place(documents, &message.place.path, Some(position..position), app)?;
    OutputService::mark_opened(app, &message);
    if let Some(shown) = summary {
        StatusMessage::set_guarded(app, shown);
    }
    Ok(())
}
