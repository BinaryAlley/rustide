//! The commands that go through the differences between the two versions that the open question shows (FILECMD-043).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandError, CommandId};

use crate::{CommandDispatcher, CommandHandler, QuestionService};

/// Goes to the next difference.
pub(crate) const NEXT_DIFFERENCE: CommandId = CommandId::new("window.next-difference");

/// Goes to the previous difference.
pub(crate) const PREVIOUS_DIFFERENCE: CommandId = CommandId::new("window.previous-difference");

/// Registers both commands. They are enabled only while a question about two versions is open, so that their keys mean something else otherwise.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_comparison_commands(app: &mut App) -> Result<(), CommandError> {
    let commands = [(NEXT_DIFFERENCE, "Next Difference", "F8", true), (PREVIOUS_DIFFERENCE, "Previous Difference", "Shift+F8", false)];
    for (id, label, shortcut, is_forward) in commands {
        let handler: CommandHandler = Rc::new(move |_, handler_app| QuestionService::show_neighbor_difference(handler_app, is_forward));
        CommandDispatcher::register(app, Command::new(id, label).with_shortcut(shortcut).with_agent_access(AgentAccess::Harmless), Some(handler))?;
        CommandDispatcher::set_enablement(app, id, Rc::new(|enablement_app| QuestionService::comparison(enablement_app).is_some()));
    }
    Ok(())
}
