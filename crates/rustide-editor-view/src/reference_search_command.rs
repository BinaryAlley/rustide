//! The command Find All References (FINDREF-001 to FINDREF-003).

use std::rc::Rc;

use gpui::{App, Context};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, ReadingNeeds};
use rustide_editor::EditorModel;
use rustide_language::ReferenceSearch;
use rustide_text::ByteOffset;
use rustide_user_interface::{CommandDispatcher, CommandHandler, FileAccess};

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETERS,
    editor_commands::{KEY_CONTEXT, target_editor},
    symbol_results_windows::{not_available, results_for_next_search, show_window},
};

/// Find All References (FINDREF-001).
pub(crate) const FIND_ALL_REFERENCES: CommandId = CommandId::new("edit.find-all-references");

/// Registers the command with its shortcuts, of which menus show the first.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is already registered.
pub(crate) fn register_reference_search(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(FIND_ALL_REFERENCES, "Find All References")
        .with_shortcut("Ctrl+K, R")
        .with_more_shortcuts(&["Shift+F12"])
        .with_shortcut_context(KEY_CONTEXT)
        .with_parameters(PATH_PARAMETERS);
    let find: CommandHandler = Rc::new(find_all_references);
    CommandDispatcher::register(app, command, Some(find))?;
    let can_find = |enabled_app: &App| target_editor(None, enabled_app).is_ok_and(|editor| editor.read(enabled_app).model().is_some());
    CommandDispatcher::set_enablement(app, FIND_ALL_REFERENCES, Rc::new(can_find));
    Ok(())
}

/// Runs [`FIND_ALL_REFERENCES`]: looks for the uses of the symbol at the caret, and shows the window for them at once (FINDREF-003).
///
/// # Errors
///
/// Returns why no search could start: the file is not open, its language has no service, or there is no window for results.
fn find_all_references(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let editor = target_editor(arguments.get("path"), app)?;
    // Without a window nothing is asked, and nothing that goes on is given up.
    let results = results_for_next_search(app).ok_or_else(not_available)?;
    let (search, needs) = editor.update(app, EditorView::search_references)?;
    results.update(app, |found, context| found.start_search(search, needs, context));
    show_window(app, &results, true)
}

impl EditorView {
    /// Asks the language service for the uses of the symbol at the caret. Dropping the search cancels it; a change of the text does not (FINDREF-005). What an
    /// agent needs to read the name of the symbol is returned with the search (MCPOPTIONS-054).
    fn search_references(&mut self, context: &mut Context<'_, Self>) -> Result<(Box<dyn ReferenceSearch>, ReadingNeeds), String> {
        let position = self.model().map_or_default(|model| model.selection().head);
        self.search_references_at(position, context)
    }

    /// Asks for the uses of the symbol at `position`, as [`Self::search_references`] does for the one at the caret (REFHINT-055).
    pub(crate) fn search_references_at(
        &mut self,
        position: ByteOffset,
        context: &mut Context<'_, Self>,
    ) -> Result<(Box<dyn ReferenceSearch>, ReadingNeeds), String> {
        self.model_mut()?;
        let snapshot = self.model().map(EditorModel::snapshot).ok_or_else(|| format!("{} is still loading.", self.file_path().display()))?;
        let needs = FileAccess::needs_of(context, self.file_path(), self.path_destination());
        match self.language_document() {
            Some(document) => Ok((document.find_references(&snapshot, position), needs)),
            None => Err(format!("No language service finds symbols in {}.", self.file_path().display())),
        }
    }
}
