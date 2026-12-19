//! The commands of the Output window that need no window (OUTPUT-061).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{CommandDispatcher, CommandHandler, DocumentWell, OutputService, message_place::open_at_place};

/// Chooses which output the Output window shows (OUTPUT-002).
pub const SELECT_OUTPUT: CommandId = CommandId::new("output.select-source");
/// Goes to the place that a message of the chosen output names: a double-click on its line (OUTPUT-050, OUTPUT-056).
pub const GO_TO_MESSAGE: CommandId = CommandId::new("output.go-to-message");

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
    description: "The position of the message's line in the chosen output, counted from 0, as the state output.text counts its lines.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Registers the commands of the outputs. Places are opened in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is already registered.
pub(crate) fn register_output_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let select: CommandHandler = Rc::new(|arguments, handler_app| OutputService::select(handler_app, arguments.get("name").unwrap_or_default()));
    CommandDispatcher::register(app, Command::new(SELECT_OUTPUT, "Show Output From").with_parameters(NAME_PARAMETERS), Some(select))?;
    let place_documents = documents.clone();
    let go_to_message: CommandHandler = Rc::new(move |arguments, handler_app| {
        let text = arguments.get("line").unwrap_or_default();
        let line = text.parse::<usize>().map_err(|_| format!("line must be a whole number from 0, not \"{text}\""))?;
        let place = OutputService::place_at(handler_app, line).ok_or_else(|| format!("Line {line} of the output names no place in a file."))?;
        open_at_place(&place_documents, &place.path, Some(place.position()..place.position()), handler_app)
    });
    CommandDispatcher::register(app, Command::new(GO_TO_MESSAGE, "Find Message in Code").with_parameters(LINE_PARAMETERS), Some(go_to_message))
}
