//! New Project and the list its toolbar button drops down (FILECMD-010 to FILECMD-012).

use std::rc::Rc;

use gpui::{App, Global};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, MenuItem};

use crate::{CommandDispatcher, CommandHandler};

/// File > New > New Project... (Ctrl+Shift+N): not implemented until its dialog is specified (FILECMD-010).
pub const NEW_PROJECT: CommandId = CommandId::new("file.new-project");
/// Opens the New Project list, or closes it when it is open: New Project's drop-down part (FILECMD-011).
pub const NEW_PROJECT_LIST: CommandId = CommandId::new("file.new-project-list");
/// Closes the New Project list without running anything: Esc or a click outside it.
pub const CLOSE_NEW_PROJECT_LIST: CommandId = CommandId::new("file.close-new-project-list");

/// Whether the New Project list is open. The main window shows it under its button while it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct NewProjectList {
    /// Whether it is open.
    is_open: bool,
}

impl Global for NewProjectList {}

impl NewProjectList {
    /// Returns whether the list is open.
    pub(crate) fn is_open(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|list| list.is_open)
    }

    /// Returns the rows of the list (FILECMD-011).
    pub(crate) fn rows() -> Vec<MenuItem> {
        vec![MenuItem::Command(NEW_PROJECT)]
    }
}

/// Registers New Project and the commands that open and close its list.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is already registered.
pub(crate) fn register_new_project_commands(app: &mut App) -> Result<(), CommandError> {
    let new_project =
        Command::new(NEW_PROJECT, "New Project...").with_shortcut("Ctrl+Shift+N").with_icon("new-project").with_agent_access(AgentAccess::UNDECIDED);
    CommandDispatcher::register_placeholder(app, new_project)?;
    let toggle: CommandHandler = Rc::new(|_, handler_app| {
        let is_open = !NewProjectList::is_open(handler_app);
        handler_app.set_global(NewProjectList { is_open });
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(NEW_PROJECT_LIST, "New Project List"), Some(toggle))?;
    let close: CommandHandler = Rc::new(|_, handler_app| {
        handler_app.set_global(NewProjectList { is_open: false });
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CLOSE_NEW_PROJECT_LIST, "Close New Project List"), Some(close))
}
