//! The commands and the state of the dialog Preview Changes (QUICKACT-011). Whoever opens it has a command of its own for that.

use std::rc::Rc;

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, StateRegistry};

use crate::{AGENT_OPERATION_NOTE, previewed_changes::PreviewedChanges, quick_action_application::number};

/// Selects a row of the tree and shows its place.
pub(crate) const SELECT_PREVIEWED_CHANGE: CommandId = CommandId::new("edit.select-previewed-change");

/// Folds or unfolds a row of the tree.
pub(crate) const TOGGLE_PREVIEWED_CHANGE: CommandId = CommandId::new("edit.toggle-previewed-change");

/// Apply in the dialog.
pub(crate) const APPLY_PREVIEWED_CHANGES: CommandId = CommandId::new("edit.apply-previewed-changes");

/// Cancel in the dialog.
pub(crate) const CANCEL_PREVIEWED_CHANGES: CommandId = CommandId::new("edit.cancel-previewed-changes");

/// The state.
const PREVIEWED_CHANGES: &str = "editor.previewed-changes";

/// What the state shows.
const DESCRIPTION: &str = "The open dialog Preview Changes, or null: its title and heading, the selected row, and code, the file that is shown as it would be after the changes, with its path, its whole text and the line of the caret, counted from 1. Its list is `rows`, the rows of the tree that show, of which there are rowCount: each with its number (row), depth, kind (changes, file or place) and text; a file with its path, a place with its first and last line in the new text, where the last is before the first when lines only go away. When a file is closed to the agent that reads this, there is only the title and isClosedToYou. That is also what an agent reads after it has asked for a preview with such a file, whether the dialog is open or not, until it runs edit.cancel-previewed-changes.";

/// The input of the commands for a row.
const ROW_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "row",
    description: "The number of the row, as the state editor.previewed-changes gives it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Registers the commands and the state.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_previewed_changes(app: &mut App) -> Result<(), CommandError> {
    let on_row = |id: CommandId, label: &'static str| Command::new(id, label).with_parameters(ROW_PARAMETERS).with_agent_access(AgentAccess::Harmless);
    let select = |arguments: &CommandArguments, run_app: &mut App| PreviewedChanges::select_row(number(arguments, "row")?, run_app);
    CommandDispatcher::register(app, on_row(SELECT_PREVIEWED_CHANGE, "Select Previewed Change"), Some(Rc::new(select)))?;
    let toggle = |arguments: &CommandArguments, run_app: &mut App| PreviewedChanges::toggle_row(number(arguments, "row")?, run_app);
    CommandDispatcher::register(app, on_row(TOGGLE_PREVIEWED_CHANGE, "Fold or Unfold Previewed Change"), Some(Rc::new(toggle)))?;
    let apply = Command::new(APPLY_PREVIEWED_CHANGES, "Apply Previewed Changes").with_result_note(AGENT_OPERATION_NOTE);
    CommandDispatcher::register_maybe_starting(app, apply, Rc::new(|_, run_app| PreviewedChanges::apply(run_app)))?;
    let cancel = Command::new(CANCEL_PREVIEWED_CHANGES, "Cancel Previewed Changes");
    CommandDispatcher::register(app, cancel, Some(Rc::new(|_, run_app| PreviewedChanges::cancel(run_app))))?;
    StateRegistry::register_long(app, PREVIEWED_CHANGES, DESCRIPTION, Rc::new(PreviewedChanges::state))
        .map_err(|id| CommandError::DuplicateId { id: CommandId::new(id) })
}
