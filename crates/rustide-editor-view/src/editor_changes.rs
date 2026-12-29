//! Changes of the text that features make from outside the editor, such as replacing in it, each as one step of its history.

use std::ops::Range;

use gpui::{Context, SharedString};
use rustide_editor::{DisplayRow, EditorModel, PreparedChange, StepId};
use rustide_text::{Bias, ByteOffset, LineIndex, ReversibleEdits, TextVersion};
use rustide_user_interface::{RecoveredText, TextFromDisk, TextStep, UndoDirection};
use rustide_workspace::TextFile;

use crate::{
    EditorView,
    editor_navigation::NavigationReport,
    editor_view::{LoadedStep, WrittenAs},
};

/// What the step is called that puts the text of the disk in place (OUTSIDE-013).
const LOADING_STEP: &str = "Load from Disk";

/// What the step is called that puts the text of a copy in place (RECOVER-042).
const RECOVERING_STEP: &str = "Recover Unsaved Work";

/// What the model calls every step that a feature makes. What the feature calls it is kept beside the model.
pub(crate) const FEATURE_STEP: &str = "Change";

/// The line at the top of the view: where it starts in the text at a version, and how many rows it is below the top, which is none or less.
pub(crate) type TopLine = (TextVersion, ByteOffset, f32);

impl EditorView {
    /// Changes the text as `step` says. The carets, the selections and what is in view stay at their text.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to the agent that wants this, the file is not open, the text was edited since the edits were worked
    /// out, or they do not fit it.
    pub(crate) fn make_step(&mut self, step: TextStep, context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        if self.changes_document() {
            return self.make_step_in_document(step, context);
        }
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
        if self.changes_document() {
            if !self.model().is_some_and(|model| model.takes(&change)) {
                return Err("The text was edited meanwhile.".to_owned());
            }
            let version = self.model_mut()?.version();
            return self.make_step_in_document(TextStep { name, version, edits: change.into_edits() }, context);
        }
        let top_line = self.top_line();
        let model = self.model_to_change(context)?;
        let version = model.version();
        let made = model.put_change(change, FEATURE_STEP).map_err(|error| error.to_string())?;
        self.follow_step(made, name, (version, top_line), context);
        Ok(made)
    }

    /// Puts `change`, which formats code, in place as the step called `name`. The carets stay before the same characters, and the first line in view stays
    /// the first (FORMAT-002). Unless it `is_asked_for`, the caret stays in view when it was, since somebody types there.
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to the agent that wants this, the file is not open, or the document has changed since.
    pub(crate) fn put_formatting(
        &mut self,
        change: PreparedChange,
        name: &'static str,
        is_asked_for: bool,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        if self.changes_document() {
            return self.put_formatting_in_document(change, name, is_asked_for, context);
        }
        let top_line = self.top_line();
        let follows_caret = !is_asked_for && self.is_caret_row_in_view();
        let model = self.model_to_change(context)?;
        let version = model.version();
        model.put_formatting(change, name).map_err(|error| error.to_string())?;
        self.follow_action(version, NavigationReport::Nothing, self.place_of_top_line(top_line), context);
        // A completion list that has opened since stays open at its word.
        self.follow_word(context);
        if follows_caret {
            self.reveal_caret();
        }
        Ok(())
    }

    /// Lets the file be written like `after` since the step `made`, the last one. Undo takes that back with the step, and Redo brings it again.
    pub(crate) fn write_after_step(&mut self, made: StepId, after: WrittenAs) {
        if let Some(before) = self.written_as().filter(|before| *before != after) {
            self.set_written_as(after);
            self.loadings.insert(made, LoadedStep { before, after });
        }
    }

    /// Puts the text of the disk in place as one step called "Load from Disk", after which the document counts as saved (OUTSIDE-013, OUTSIDE-014). The first
    /// line in view that is in the new text too stays at its place on the screen; without one the number of the line at the top counts (OUTSIDE-012).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to whoever wants this, the file is not open, or the text has changed since.
    pub(crate) fn put_loaded_text(&mut self, text: TextFromDisk, context: &mut Context<'_, Self>) -> Result<(), String> {
        let anchor = self.anchor_after_loading(&text);
        let before = self.written_as().ok_or_else(|| "The file is not open.".to_owned())?;
        let after = (text.encoding, text.line_ending.unwrap_or(before.1));
        let model = self.model_to_change(context)?;
        let version = model.version();
        let made = model.put_loaded_text(text.change, after.1, LOADING_STEP).map_err(|error| error.to_string())?;
        self.set_written_as(after);
        if let Some(snapshot) = self.model().map(EditorModel::snapshot) {
            self.change_tracking.reset();
            self.change_tracking.open(snapshot);
        }
        if let Some(id) = made {
            self.loadings.entry(id).or_insert(LoadedStep { before, after }).after = after;
            self.close_completion(context);
            self.drop_awaited_commits();
            self.follow_action(version, NavigationReport::Nothing, anchor, context);
        } else {
            self.follow_change_tracking(context);
        }
        // The encoding shows in the window, and that the text counts as saved.
        context.notify();
        Ok(())
    }

    /// Puts the text of a copy in place that a crash has left behind, as one step called "Recover Unsaved Work", which takes the encoding and the line breaks
    /// along. The document has unsaved changes afterwards. When its file could not be read, it gets the text as if that had been read (RECOVER-042).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the document is closed to whoever wants this, it is still being read, or the text has changed since.
    pub(crate) fn put_recovered_text(&mut self, recovered: RecoveredText, context: &mut Context<'_, Self>) -> Result<(), String> {
        let RecoveredText { text, change, encoding, line_ending } = recovered;
        let Some(before) = self.written_as() else {
            self.check_access(context)?;
            if self.load_error().is_none() {
                return Err("it is still being read".to_owned());
            }
            self.finish_load(Ok(TextFile { text: text.to_string(), encoding, line_ending }.into()), context);
            self.mark_file_missing_text(context);
            return Ok(());
        };
        let change = change.ok_or("it was read meanwhile")?;
        let made = self.make_prepared_step(change, RECOVERING_STEP.into(), context)?;
        let after = (encoding, line_ending.unwrap_or(before.1));
        self.set_written_as(after);
        match made {
            Some(id) => drop(self.loadings.insert(id, LoadedStep { before, after })),
            // The text is the one that the document has, but it is not the one that its file was to get.
            None => self.mark_file_missing_text(context),
        }
        context.notify();
        Ok(())
    }

    /// Returns the line that stays where it is on the screen when `text` is put in place, as its number then, and how many rows it is below the top of the
    /// view.
    fn anchor_after_loading(&self, text: &TextFromDisk) -> Option<(LineIndex, f32)> {
        let display = self.model()?.outlining().display_map();
        let top_row = self.row_at_top().get();
        let rows = top_row..top_row.saturating_add(self.rows_below_top()).min(display.row_count());
        let place = |row: usize| (display.line_of_row(DisplayRow::new(row)), self.offset_of_row(DisplayRow::new(row)) - self.scroll_top);
        let mut places = rows.map(place);
        places.find_map(|(line, offset)| Some((text.line_now(line)?, offset))).or_else(|| Some(place(top_row)))
    }

    /// Records that the document counts as changed although its text is still the text of its file, because the file is gone from the disk (OUTSIDE-030).
    pub(crate) fn mark_file_missing_text(&mut self, context: &mut Context<'_, Self>) {
        if let Ok(model) = self.model_mut() {
            model.mark_modified();
        }
        context.notify();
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
    pub(crate) fn follow_step(&mut self, made: Option<StepId>, name: SharedString, before: (TextVersion, Option<TopLine>), context: &mut Context<'_, Self>) {
        let Some(id) = made else { return };
        self.step_names.insert(id, name);
        self.follow_change(before.0, before.1, context);
    }

    /// Returns the line at the top of the view.
    pub(crate) fn top_line(&self) -> Option<TopLine> {
        let model = self.model()?;
        let display = model.outlining().display_map();
        let line = display.line_of_row(self.row_at_top());
        let start = model.snapshot().line_start(line)?;
        Some((model.version(), start, self.offset_of_row(display.row_of_line(line)) - self.scroll_top))
    }

    /// Scrolls so that `top_line`, which was at the top of the view before the text changed, is where it was, wherever the text has it now. This is for a
    /// view that the change did not come from, such as the other pane of a split editor (SPLIT-012): a place that waits to be shown goes on waiting.
    pub(crate) fn keep_top_line(&mut self, top_line: Option<TopLine>) {
        let line = top_line.and_then(|(version, start, offset)| Some((line_now(self.model()?, version, start)?, offset)));
        let Some((line, offset_from_top)) = line else {
            self.follow_rows();
            return;
        };
        let waiting_place = self.waiting_place.take();
        self.keep_line_at(line, offset_from_top);
        self.waiting_place = waiting_place;
    }

    /// Brings everything up to date after a change that found the text at `version`, with what was in view still there.
    fn follow_change(&mut self, version: TextVersion, top_line: Option<TopLine>, context: &mut Context<'_, Self>) {
        self.close_completion(context);
        self.follow_action(version, NavigationReport::Nothing, self.place_of_top_line(top_line), context);
    }

    /// Returns in which line `top_line` is now, and how many rows below the top of the view it was.
    fn place_of_top_line(&self, top_line: Option<TopLine>) -> Option<(LineIndex, f32)> {
        let (seen_version, start, offset) = top_line?;
        Some((line_now(self.model()?, seen_version, start)?, offset))
    }
}

/// Returns the line in which the place `start` of the text at `version` is now.
pub(crate) fn line_now(model: &EditorModel, version: TextVersion, start: ByteOffset) -> Option<LineIndex> {
    let offset = model.map_offset(start, version, Bias::Left).ok()?;
    Some(model.snapshot().line_of(offset))
}
