//! Changes of the text that features make from outside the editor, such as replacing in it, each as one step of its history.

use std::ops::Range;

use gpui::{Context, SharedString};
use rustide_editor::{DisplayRow, EditorModel, PreparedChange, StepId};
use rustide_text::{Bias, ByteOffset, LineIndex, ReversibleEdits, TextVersion};
use rustide_user_interface::{TextStep, UndoDirection};

use crate::{
    EditorView,
    editor_geometry::{to_count, to_float},
    editor_navigation::NavigationReport,
};

/// What the model calls every step that a feature makes. What the feature calls it is kept beside the model.
const FEATURE_STEP: &str = "Change";

/// The line at the top of the view: where it starts in the text at a version, and how many rows it is below the top, which is none or less.
type TopLine = (TextVersion, ByteOffset, f32);

impl EditorView {
    /// Changes the text as `step` says. The carets, the selections and what is in view stay at their text.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to the agent that wants this, the file is not open, the text was edited since the edits were worked
    /// out, or they do not fit it.
    pub(crate) fn make_step(&mut self, step: TextStep, context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        let top_line = self.top_line();
        let model = self.model_to_change(context)?;
        let version = model.version();
        if version != step.version {
            return Err("The text was edited meanwhile.".to_owned());
        }
        let made = model.change_text(step.edits, FEATURE_STEP).map_err(|error| error.to_string())?;
        self.follow_step(made, step.name, (version, top_line), context);
        Ok(made)
    }

    /// Puts `change` in place, which was worked out in the background, as the step called `name`, like [`Self::make_step`].
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to the agent that wants this, the file is not open, or the document has changed since.
    pub(crate) fn make_prepared_step(&mut self, change: PreparedChange, name: SharedString, context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        let top_line = self.top_line();
        let model = self.model_to_change(context)?;
        let version = model.version();
        let made = model.put_change(change, FEATURE_STEP).map_err(|error| error.to_string())?;
        self.follow_step(made, name, (version, top_line), context);
        Ok(made)
    }

    /// Takes `change` back, which was made in the file before it was opened, and records it as the step called `name` that Redo makes next.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to the agent that wants this, the file is not open, the change does not fit its text, or it was
    /// edited since it was opened.
    pub(crate) fn reverse_change(&mut self, change: &ReversibleEdits, name: SharedString, context: &mut Context<'_, Self>) -> Result<StepId, String> {
        let top_line = self.top_line();
        let model = self.model_to_change(context)?;
        let version = model.version();
        let taken = model.take_back_change(change, FEATURE_STEP).map_err(|error| error.to_string())?;
        let id = taken.ok_or_else(|| "The text was edited since it was opened.".to_owned())?;
        self.step_names.insert(id, name);
        self.follow_change(version, top_line, context);
        Ok(id)
    }

    /// Returns which steps stand at the positions `range` of the list for `direction`.
    pub(crate) fn steps_at(&self, direction: UndoDirection, range: Range<usize>) -> Vec<StepId> {
        self.model().map_or_else(Vec::new, |model| match direction {
            UndoDirection::Undo => model.undo_step_ids(range),
            UndoDirection::Redo => model.redo_step_ids(range),
        })
    }

    /// Returns what the steps at the positions `range` of the list for `direction` are called (UNDOREDO-030).
    pub(crate) fn names_of_steps(&self, direction: UndoDirection, range: Range<usize>) -> Vec<SharedString> {
        let names = self.model().map_or_else(Vec::new, |model| match direction {
            UndoDirection::Undo => model.undo_step_names(range.clone()),
            UndoDirection::Redo => model.redo_step_names(range.clone()),
        });
        let ids = self.steps_at(direction, range);
        ids.iter().zip(names).map(|(id, name)| self.step_names.get(id).cloned().unwrap_or_else(|| SharedString::new_static(name))).collect()
    }

    /// Keeps that the step `made` is called `name`, if there is one, and brings everything up to date after it. `before` is the version of the text before it,
    /// and what was at the top of the view.
    fn follow_step(&mut self, made: Option<StepId>, name: SharedString, before: (TextVersion, Option<TopLine>), context: &mut Context<'_, Self>) {
        let Some(id) = made else { return };
        self.step_names.insert(id, name);
        self.follow_change(before.0, before.1, context);
    }

    /// Returns the line at the top of the view.
    fn top_line(&self) -> Option<TopLine> {
        let model = self.model()?;
        let display = model.outlining().display_map();
        let line = display.line_of_row(DisplayRow::new(to_count(self.scroll_top)));
        let start = model.snapshot().line_start(line)?;
        Some((model.version(), start, to_float(display.row_of_line(line).get()) - self.scroll_top))
    }

    /// Brings everything up to date after a change that found the text at `version`, with what was in view still there.
    fn follow_change(&mut self, version: TextVersion, top_line: Option<TopLine>, context: &mut Context<'_, Self>) {
        self.close_completion(context);
        let anchor = top_line.and_then(|(seen_version, start, offset)| Some((self.model().and_then(|model| line_now(model, seen_version, start))?, offset)));
        self.follow_action(version, NavigationReport::Nothing, anchor, context);
    }
}

/// Returns the line in which the place `start` of the text at `version` is now.
fn line_now(model: &EditorModel, version: TextVersion, start: ByteOffset) -> Option<LineIndex> {
    let offset = model.map_offset(start, version, Bias::Left).ok()?;
    Some(model.snapshot().line_of(offset))
}
