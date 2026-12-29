//! The commands and the state of the open rename (RENAME-018, RENAME-023 and RENAME-035). They act on the one of the window, wherever the keyboard is.

use std::rc::Rc;

use gpui::{App, Entity, Task};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, StatePart, StateRegistry};
use serde_json::Value;

use crate::{
    AGENT_OPERATION_NOTE, EditorView,
    rename::{AGENT_ACCESS, renaming_editor},
    rename_box::NONE_OPEN,
    rename_change_preview::{RenamePurpose, register_preview_rename},
};

/// Enter in the box.
pub(crate) const APPLY_RENAME: CommandId = CommandId::new("edit.apply-rename");

/// Esc in the box.
pub(crate) const CANCEL_RENAME: CommandId = CommandId::new("edit.cancel-rename");

/// Types into the box.
const SET_NEW_NAME: CommandId = CommandId::new("edit.set-new-name");

/// The key context that the text has beside its own while a person has a rename open, so that Enter and Esc act on that (RENAME-018).
pub(crate) const OPEN_RENAME_KEY_CONTEXT: &str = "OpenRename";

/// The key context that the text has in place of [`OPEN_RENAME_KEY_CONTEXT`] while an agent has a rename open: Esc and Undo take away what is drawn of it, but
/// Enter does not confirm it (RENAME-035).
pub(crate) const RENAME_OF_AGENT_KEY_CONTEXT: &str = "RenameOfAgent";

/// The state.
const RENAME_STATE: &str = "editor.rename";

/// What the state shows.
const DESCRIPTION: &str = "The open rename, or null: path, the document in which it was started, oldName, newName, isSearching while the places are not known, isValid, isBeingMade, referenceCount and fileCount, how much will change, conflictCount and hasMoreConflicts, where the new name collides with another symbol, includeOverloads, includeComments and includeStrings, what else is renamed, renameFile, whether the file of a type is renamed with it: kind, which is none for what is no type, same when the file has its name, or different, isOn, isEnabled and newPath, the path that the file would get; all four are null while searching, and the last three also while the new name is being looked at and for an agent that may not use the new path, overloads, which is none, optional or always, or null while searching, and areOptionsShown, whether the box shows these check boxes. The counts leave out files that are closed to the agent that reads this. Its list is `places`, of which there are placeCount: each with its path, line and column, counted from 1; the line and column are null when the file has another text now. arePlacesListed is false until the places were looked up. hasOmittedPlaces says that there are places or collisions in files that are closed to the agent that reads this. When the document is closed to it, there is only isClosedToYou.";

/// The input of [`SET_NEW_NAME`].
const NAME_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "name", description: "The new name, in place of what is in the box.", kind: ParameterKind::Text, is_required: true }];

/// Registers the commands and the state.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_rename_box(app: &mut App) -> Result<(), CommandError> {
    let set = |arguments: &CommandArguments, run_app: &mut App| {
        let name = arguments.get("name").ok_or_else(|| "The name is missing.".to_owned())?;
        editor_with_box(run_app)?.update(run_app, |view, context| view.set_new_name(name, context))
    };
    let set_command = Command::new(SET_NEW_NAME, "Set New Name").with_parameters(NAME_PARAMETERS).with_agent_access(AgentAccess::Harmless);
    CommandDispatcher::register(app, set_command, Some(Rc::new(set)))?;
    let apply = Command::new(APPLY_RENAME, "Apply Rename")
        .with_shortcut("Enter")
        .with_shortcut_context(OPEN_RENAME_KEY_CONTEXT)
        .with_result_note(AGENT_OPERATION_NOTE)
        .with_agent_access(AGENT_ACCESS);
    // As for `edit.rename`, the permission is asked for once the files are known.
    CommandDispatcher::set_agent_needs(app, APPLY_RENAME, Rc::new(|_, _| Ok(Vec::new())));
    let run_apply = |_: &CommandArguments, run_app: &mut App| {
        editor_with_box(run_app)?.update(run_app, |view, context| view.confirm_open_rename(RenamePurpose::Apply, context))
    };
    CommandDispatcher::register_maybe_starting(app, apply, Rc::new(run_apply))?;
    register_preview_rename(app)?;
    let cancel = Command::new(CANCEL_RENAME, "Cancel Rename")
        .with_shortcut("Esc")
        // Undo itself is disabled in a document that has nothing to take back.
        .with_more_shortcuts(&["Ctrl+Z", "Alt+Backspace"])
        .with_shortcut_context(OPEN_RENAME_KEY_CONTEXT)
        .with_further_context(RENAME_OF_AGENT_KEY_CONTEXT)
        .with_agent_access(AgentAccess::Harmless);
    let run_cancel = |_: &CommandArguments, run_app: &mut App| editor_with_box(run_app)?.update(run_app, EditorView::cancel_open_rename);
    CommandDispatcher::register(app, cancel, Some(Rc::new(run_cancel)))?;
    let read = |read_app: &App, part: StatePart| editor_with_box(read_app).map_or(Value::Null, |editor| editor.read(read_app).rename_state(part, read_app));
    StateRegistry::register_long(app, RENAME_STATE, DESCRIPTION, Rc::new(read)).map_err(|id| CommandError::DuplicateId { id: CommandId::new(id) })?;
    let prepare = |prepare_app: &mut App| {
        editor_with_box(prepare_app).map_or_else(|_| Task::ready(()), |editor| editor.update(prepare_app, EditorView::list_rename_places))
    };
    StateRegistry::set_preparation(app, RENAME_STATE, Rc::new(prepare));
    Ok(())
}

/// Returns the editor with the open rename of the window.
///
/// # Errors
///
/// Returns that there is none.
pub(crate) fn editor_with_box(app: &App) -> Result<Entity<EditorView>, String> {
    renaming_editor(app).filter(|editor| editor.read(app).rename_box.is_some()).ok_or_else(|| NONE_OPEN.to_owned())
}
