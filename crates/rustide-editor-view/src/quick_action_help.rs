//! Opening the help about what a quick action fixes, the link in the heading of its preview (QUICKACT-009, QUICKACT-010).

use std::rc::Rc;

use gpui::{App, Context};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, PermissionNeed};
use rustide_language::{QuickActionId, QuickActionListId};
use rustide_user_interface::{CommandDispatcher, RUN_PROGRAMS};

use crate::{
    EditorView,
    editor_commands::target_editor,
    quick_action_application::{APPLY_PARAMETERS, DOES_NOT_FIT, number},
};

/// Opens the page about what a quick action fixes.
pub(crate) const OPEN_QUICK_ACTION_HELP: CommandId = CommandId::new("edit.open-quick-action-help");

/// Registers [`OPEN_QUICK_ACTION_HELP`]. It starts a browser, so agents need the permission for running programs.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_quick_action_help(app: &mut App) -> Result<(), CommandError> {
    let open = Command::new(OPEN_QUICK_ACTION_HELP, "Open Help of Quick Action")
        .with_parameters(APPLY_PARAMETERS)
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
    let run = |arguments: &CommandArguments, run_app: &mut App| {
        let list = QuickActionListId::new(number(arguments, "list")?);
        let action = QuickActionId::new(number(arguments, "action")?);
        target_editor(arguments.get("path"), run_app)?.update(run_app, |view, context| view.open_quick_action_help(list, action, context))
    };
    CommandDispatcher::register(app, open, Some(Rc::new(run)))
}

impl EditorView {
    /// Opens the page about what `action` of `list` fixes.
    fn open_quick_action_help(&self, list: QuickActionListId, action: QuickActionId, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (_, offered) = self.offered_actions(list, context).ok_or_else(|| DOES_NOT_FIT.to_owned())?;
        let action = offered.action(action).ok_or_else(|| "The list does not have this action.".to_owned())?;
        let address = action.diagnostic.as_ref().and_then(|diagnostic| self.help_address(&diagnostic.id));
        let address = address.ok_or_else(|| format!("There is no help for \"{}\".", action.title))?;
        Self::open_help_page(&address, context)
    }
}
