//! Opening the help about a diagnostic: the link in the box at the pointer (DIAG-064), and what the one in the preview of a quick action shares with it.

use std::{rc::Rc, sync::Arc};

use gpui::{App, Context, Window};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_editor::EditorModel;
use rustide_user_interface::{CommandDispatcher, RUN_PROGRAMS, WebPages};

use crate::{EditorView, completion_commands::PATH_PARAMETER, editor_commands::target_editor, editor_view::report};

/// Opens the page about a diagnostic of a document.
const OPEN_DIAGNOSTIC_HELP: CommandId = CommandId::new("edit.open-diagnostic-help");

/// The input of [`OPEN_DIAGNOSTIC_HELP`].
const HELP_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "id",
        description: "The id of one of the document's diagnostics, such as CS0246, as the state diagnostics of the document gives it.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// Registers [`OPEN_DIAGNOSTIC_HELP`]. It starts a browser, so agents need the permission for running programs.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_diagnostic_help(app: &mut App) -> Result<(), CommandError> {
    let open = Command::new(OPEN_DIAGNOSTIC_HELP, "Open Help of Diagnostic")
        .with_parameters(HELP_PARAMETERS)
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
    let run = |arguments: &CommandArguments, run_app: &mut App| {
        let id = arguments.get("id").ok_or_else(|| "The command needs id.".to_owned())?;
        target_editor(arguments.get("path"), run_app)?.update(run_app, |view, context| {
            let address = view.help_address(id).ok_or_else(|| format!("There is no help for \"{id}\"."))?;
            EditorView::open_help_page(&address, context)
        })
    };
    CommandDispatcher::register(app, open, Some(Rc::new(run)))
}

impl EditorView {
    /// Returns the address of the help about the diagnostic with the id `id`, which the document has, or `None` when it has none that can be opened.
    pub(crate) fn help_address(&self, id: &str) -> Option<Arc<str>> {
        let found = self.model().and_then(EditorModel::diagnostics)?;
        found.diagnostics.iter().filter(|known| *known.id == *id).find_map(|known| known.help_address.clone().filter(|address| WebPages::is_address(address)))
    }

    /// Opens the page at `address` in the browser. The status bar says it when that fails.
    ///
    /// # Errors
    ///
    /// Returns why no page can be opened.
    pub(crate) fn open_help_page(address: &str, context: &Context<'_, Self>) -> Result<(), String> {
        let opening = WebPages::open(context, address)?;
        context
            .spawn(async move |_, task_context| {
                if let Err(error) = opening.await {
                    task_context.update(|app| report(app, format!("The page cannot be opened: {error}.")));
                }
            })
            .detach();
        Ok(())
    }

    /// Does with a click on the id of a diagnostic in the box what the command does, and closes the box.
    pub(crate) fn click_diagnostic_help(&mut self, id: &str, window: &mut Window, context: &mut Context<'_, Self>) {
        self.close_information(context);
        self.run_for_press(OPEN_DIAGNOSTIC_HELP, &CommandArguments::default().with("id", id), window, context);
    }
}
