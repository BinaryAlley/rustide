//! Undo and Redo in the text editor (specs/shell/undo-redo.md).

use gpui::Context;
use rustide_user_interface::UndoDirection;

use crate::{
    EditorView,
    editor_navigation::{NavigationReport, expand_regions_hiding},
};

impl EditorView {
    /// Undoes, or redoes, the next `count` steps as one change of the text (UNDOREDO-035 to UNDOREDO-041): the completion list closes, items that are awaited
    /// are dropped (COMPLETION-185), the carets are where the last of the steps puts them, a region that hides the main one is expanded, and the colors, the
    /// analysis, the navigation history and the scroll position follow once, for the final text. While a rename is open, undoing only gives that up
    /// (RENAME-018, RENAME-035).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to the agent that wants this, the file is not open, there are not that many steps, or the edits were
    /// rejected.
    pub(crate) fn undo_or_redo(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.close_completion(context);
        self.check_access(context)?;
        self.drop_awaited_commits();
        if direction == UndoDirection::Undo && self.rename_box.is_some() && !self.is_rename_changing() {
            self.give_up_rename("It was undone.", context);
            context.notify();
            return Ok(());
        }
        let model = self.model_to_change(context)?;
        let version = model.version();
        let taken = match direction {
            UndoDirection::Undo => model.undo_step_ids(0..count),
            UndoDirection::Redo => model.redo_step_ids(0..count),
        };
        let is_taken = match direction {
            UndoDirection::Undo => model.undo_steps(count),
            UndoDirection::Redo => model.redo_steps(count),
        };
        if !is_taken.map_err(|error| error.to_string())? {
            return Err(format!("There are no {count} steps to {}.", direction.word().to_lowercase()));
        }
        let caret = model.selection().head;
        expand_regions_hiding(model, caret);
        let place = (model.version(), model.selections().clone());
        self.place_of_step = Some(place);
        // The last of these steps that brought a way of writing the file with it counts.
        if let Some(step) = taken.iter().rev().find_map(|id| self.loadings.get(id).copied()) {
            self.set_written_as(match direction {
                UndoDirection::Undo => step.before,
                UndoDirection::Redo => step.after,
            });
        }
        // A large step brings back the text from before it as it was kept, and that was perhaps not measured yet.
        self.measure_lines(context);
        self.follow_action(version, NavigationReport::MovementsAndEdits, None, context);
        Ok(())
    }
}
