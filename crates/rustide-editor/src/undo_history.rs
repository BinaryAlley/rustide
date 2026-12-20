//! The [`UndoHistory`] type.

use std::{mem, ops::Range, sync::Arc};

use rustide_text::{EditedText, TextEdit, TextError, compose_edits};

use crate::{SavePoint, Selections, StepId, text_followers::TextFollowers};

/// The changes that can be undone and redone. Each entry is one user action, such as typing a run of characters,
/// and may hold several steps; undoing applies their inverses in reverse order.
#[derive(Debug, Clone, Default)]
pub(crate) struct UndoHistory {
    /// The actions that can be undone, oldest first.
    undo: Vec<UndoEntry>,
    /// The actions that can be redone, most recently undone last.
    redo: Vec<UndoEntry>,
    /// The name the next entry gets.
    next_name: &'static str,
    /// The number the next entry gets.
    next_id: u64,
    /// Whether the next typing may join the newest entry; caret movement ends a run of typing.
    can_merge: bool,
    /// The entries that cannot be redone any more and hold so much that freeing them takes long.
    discarded: Vec<UndoEntry>,
    /// The newest entry when the document was saved: the document is unmodified while it is the newest again.
    saved: Option<u64>,
    /// Whether the document counts as changed although it stands at its save point, because its file is gone from the disk (OUTSIDE-030).
    is_marked_modified: bool,
}

impl UndoHistory {
    /// Sets what the action whose steps are recorded next is called in the lists of steps.
    pub(crate) const fn name_next(&mut self, name: &'static str) {
        self.next_name = name;
    }

    /// Records `step`, made by an action of `kind`; typing that follows typing joins its entry, and so does the rest of
    /// an action (`EditKind::Continuation`).
    pub(crate) fn record(&mut self, step: UndoStep, kind: EditKind) {
        self.discarded.extend(self.redo.drain(..).filter(|entry| entry.other_side.is_some()));
        let can_join = match kind {
            EditKind::Typing => self.can_merge,
            EditKind::Continuation => true,
            EditKind::Loading | EditKind::Other => false,
        };
        let saved = self.saved;
        let joins = |last: &UndoEntry| (kind == EditKind::Continuation || last.kind == EditKind::Typing) && Some(last.id) != saved;
        if let Some(last) = self.undo.last_mut().filter(|last| can_join && joins(last) && last.after == step.before) {
            last.after = step.after.clone();
            last.steps.push(Arc::new(step));
            last.other_side = None;
            return;
        }
        let entry = self.new_entry(step, self.next_name, kind);
        self.undo.push(entry);
        self.can_merge = kind == EditKind::Typing;
    }

    /// Records `step`, which put the text of the disk in place, as the action called `name`. When the newest action did that too, both become one that goes
    /// back to the text before the first of them (OUTSIDE-013). Returns whether it is an action of its own.
    ///
    /// # Errors
    ///
    /// Returns a [`TextError`] when the steps do not follow each other; nothing is recorded then.
    pub(crate) fn record_loading(&mut self, step: UndoStep, name: &'static str) -> Result<bool, TextError> {
        let Some(last) = self.undo.last_mut().filter(|last| last.kind == EditKind::Loading) else {
            self.name_next(name);
            self.record(step, EditKind::Loading);
            return Ok(true);
        };
        let edits = compose_edits(last.steps.iter().map(|earlier| earlier.edits.as_slice()).chain([step.edits.as_slice()]))?;
        let inverse = compose_edits([step.inverse.as_slice()].into_iter().chain(last.steps.iter().rev().map(|earlier| earlier.inverse.as_slice())))?;
        last.after = step.after.clone();
        last.steps = vec![Arc::new(UndoStep { edits, inverse, before: last.before.clone(), after: step.after })];
        last.other_side = None;
        self.discarded.extend(self.redo.drain(..).filter(|entry| entry.other_side.is_some()));
        self.can_merge = false;
        Ok(false)
    }

    /// Keeps `other_side` with the next action in `direction`, so that going through it takes over what is there already.
    pub(crate) fn keep_other_side(&mut self, direction: HistoryDirection, other_side: OtherSide) {
        if let Some(entry) = self.list_mut(direction).last_mut() {
            entry.other_side = Some(other_side);
        }
    }

    /// Ends the current run of typing, so the next typing starts a new entry.
    pub(crate) const fn break_merging(&mut self) {
        self.can_merge = false;
    }

    /// Takes the newest action to undo, moving it to the redo list.
    pub(crate) fn take_undo(&mut self) -> Option<UndoEntry> {
        let entry = self.undo.pop()?;
        self.redo.push(entry.clone());
        self.can_merge = false;
        Some(entry)
    }

    /// Takes the most recently undone action to redo, moving it back to the undo list.
    pub(crate) fn take_redo(&mut self) -> Option<UndoEntry> {
        let entry = self.redo.pop()?;
        self.undo.push(entry.clone());
        self.can_merge = false;
        Some(entry)
    }

    /// Returns the point the history is at now.
    pub(crate) fn save_point(&self) -> SavePoint {
        SavePoint(self.undo.last().map(|entry| entry.id))
    }

    /// Records that the document was saved as it was at `point`.
    pub(crate) const fn mark_saved_at(&mut self, point: SavePoint) {
        self.saved = point.0;
        self.is_marked_modified = false;
        self.can_merge = false;
    }

    /// Records that the document was saved as it is now.
    pub(crate) fn mark_saved(&mut self) {
        self.mark_saved_at(self.save_point());
    }

    /// Records that the document counts as changed although its text stands at its save point, because its file is gone from the disk (OUTSIDE-030).
    pub(crate) const fn mark_modified(&mut self) {
        self.is_marked_modified = true;
        self.can_merge = false;
    }

    /// Returns whether the document differs from when it was last saved or opened.
    pub(crate) fn is_modified(&self) -> bool {
        self.is_marked_modified || self.undo.last().map(|entry| entry.id) != self.saved
    }

    /// Returns whether there is an action to undo.
    pub(crate) const fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Returns whether there is an action to redo.
    pub(crate) const fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Returns the number of actions that can be undone.
    pub(crate) const fn undo_count(&self) -> usize {
        self.undo.len()
    }

    /// Returns the number of actions that can be redone.
    pub(crate) const fn redo_count(&self) -> usize {
        self.redo.len()
    }

    /// Returns the names of the actions that can be undone at the positions `range`, counted from the newest.
    pub(crate) fn undo_names(&self, range: Range<usize>) -> Vec<&'static str> {
        newest_in(&self.undo, range).map(|entry| entry.name).collect()
    }

    /// Returns the names of the actions that can be redone at the positions `range`, counted from the one undone last.
    pub(crate) fn redo_names(&self, range: Range<usize>) -> Vec<&'static str> {
        newest_in(&self.redo, range).map(|entry| entry.name).collect()
    }

    /// Returns which action was made last, or `None` when there is nothing to undo.
    pub(crate) fn newest(&self) -> Option<StepId> {
        self.undo.last().map(|entry| StepId(entry.id))
    }

    /// Returns which actions can be undone at the positions `range`, counted from the newest.
    pub(crate) fn undo_ids(&self, range: Range<usize>) -> Vec<StepId> {
        newest_in(&self.undo, range).map(|entry| StepId(entry.id)).collect()
    }

    /// Returns which actions can be redone at the positions `range`, counted from the one undone last.
    pub(crate) fn redo_ids(&self, range: Range<usize>) -> Vec<StepId> {
        newest_in(&self.redo, range).map(|entry| StepId(entry.id)).collect()
    }

    /// Records `step`, called `name`, as an action that was undone just now, although it was made before this history began: redoing it is what comes next. If
    /// the text was saved, it is as it was before that. The history must hold nothing to undo, because that would not fit the text any more.
    pub(crate) fn record_undone(&mut self, step: UndoStep, name: &'static str) -> StepId {
        let was_saved = !self.is_modified();
        let entry = self.new_entry(step, name, EditKind::Other);
        let id = entry.id;
        self.redo.push(entry);
        if was_saved {
            self.saved = Some(id);
        }
        self.can_merge = false;
        StepId(id)
    }

    /// Returns the changes that undo the newest `count` actions, in the order to make them.
    pub(crate) fn undoing(&self, count: usize) -> impl Iterator<Item = &[TextEdit]> {
        newest_in(&self.undo, 0..count).flat_map(|entry| entry.steps.iter().rev()).map(|step| step.inverse.as_slice())
    }

    /// Returns the changes that redo the `count` actions undone last, in the order to make them.
    pub(crate) fn redoing(&self, count: usize) -> impl Iterator<Item = &[TextEdit]> {
        newest_in(&self.redo, 0..count).flat_map(|entry| entry.steps.iter()).map(|step| step.edits.as_slice())
    }

    /// Returns how many of the next `count` actions in `direction` come before one that has another side to take over.
    pub(crate) fn count_without_other_side(&self, direction: HistoryDirection, count: usize) -> usize {
        self.list(direction).iter().rev().take(count).take_while(|entry| entry.other_side.is_none()).count()
    }

    /// Returns the other side of the next action in `direction`, for putting the side in its place that is left now.
    pub(crate) fn other_side_mut(&mut self, direction: HistoryDirection) -> Option<&mut OtherSide> {
        self.list_mut(direction).last_mut()?.other_side.as_mut()
    }

    /// Takes the entries whose freeing takes long and that nothing needs any more.
    pub(crate) fn take_discarded(&mut self) -> Vec<UndoEntry> {
        mem::take(&mut self.discarded)
    }

    /// Returns the actions that are gone through in `direction`, the next one last.
    fn list(&self, direction: HistoryDirection) -> &[UndoEntry] {
        match direction {
            HistoryDirection::Undo => &self.undo,
            HistoryDirection::Redo => &self.redo,
        }
    }

    /// Returns the actions of [`Self::list`] for changing them.
    const fn list_mut(&mut self, direction: HistoryDirection) -> &mut Vec<UndoEntry> {
        match direction {
            HistoryDirection::Undo => &mut self.undo,
            HistoryDirection::Redo => &mut self.redo,
        }
    }

    /// Returns a new entry for `step`, which an action of `kind` called `name` has made.
    fn new_entry(&mut self, step: UndoStep, name: &'static str, kind: EditKind) -> UndoEntry {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        UndoEntry { id, name, kind, before: step.before.clone(), after: step.after.clone(), steps: vec![Arc::new(step)], other_side: None }
    }

    /// Takes the newest `count` actions to undo, as [`Self::take_undo`] does one, and returns the last one taken.
    pub(crate) fn take_undos(&mut self, count: usize) -> Option<UndoEntry> {
        let kept = self.undo.len().saturating_sub(count.checked_sub(1)?);
        self.redo.extend(self.undo.drain(kept..).rev());
        self.take_undo()
    }

    /// Takes the `count` actions undone last, as [`Self::take_redo`] does one, and returns the last one taken.
    pub(crate) fn take_redos(&mut self, count: usize) -> Option<UndoEntry> {
        let kept = self.redo.len().saturating_sub(count.checked_sub(1)?);
        self.undo.extend(self.redo.drain(kept..).rev());
        self.take_redo()
    }
}

/// Which way the history is gone through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryDirection {
    /// Back, from the newest action on.
    Undo,
    /// Forward again, from the action undone last on.
    Redo,
}

/// The text on the other side of an action, with everything that follows it: before the action while it can be undone, and after it while it can be redone.
/// Going there takes it over, so it takes no longer for an action with very many edits than for a small one.
#[derive(Debug, Clone)]
pub(crate) struct OtherSide {
    /// The change that led from there to here.
    pub(crate) edited: EditedText,
    /// What follows the text there.
    pub(crate) followers: TextFollowers,
}

/// One user action.
#[derive(Debug, Clone)]
pub(crate) struct UndoEntry {
    /// The entry's number.
    id: u64,
    /// What the action is called.
    name: &'static str,
    /// What made it.
    kind: EditKind,
    /// The selections before the action.
    pub(crate) before: Selections,
    /// The selections after the action.
    pub(crate) after: Selections,
    /// The changes, in the order they were made. Copies share them.
    pub(crate) steps: Vec<Arc<UndoStep>>,
    /// The text on the other side, when it was kept.
    other_side: Option<OtherSide>,
}

/// One change: the edits made, and the edits that undo them.
#[derive(Debug, Clone)]
pub(crate) struct UndoStep {
    /// The edits, in the text before them.
    pub(crate) edits: Vec<TextEdit>,
    /// The edits that undo them, in the text after them.
    pub(crate) inverse: Vec<TextEdit>,
    /// The selections before the change.
    pub(crate) before: Selections,
    /// The selections after the change.
    pub(crate) after: Selections,
}

/// What made a change, which decides whether it joins the previous undo entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EditKind {
    /// Characters typed one after another.
    Typing,
    /// The text of the disk was put in place, because something else has changed the file.
    Loading,
    /// Anything else: deleting, pasting, indenting, a new line.
    Other,
    /// The second change of the action whose change was recorded just before, such as the indentation Enter writes
    /// once the line is broken: it always joins that action's entry.
    Continuation,
}

/// How a change enters the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EditRecord {
    /// What made the change.
    pub(crate) kind: EditKind,
    /// What its step is called in the lists of steps (UNDOREDO-030).
    pub(crate) name: &'static str,
}

/// What becomes of collapsed regions when an edit changes text that they hide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegionReach {
    /// They expand, so that people see what they edit (EDITOR-123).
    Expands,
    /// They stay collapsed, because the edit is one of many that were not made by hand (QUICKFIND-024).
    StaysCollapsed,
}

impl EditRecord {
    /// Characters typed, which join the run of typing before them.
    pub(crate) const TYPING: Self = Self { kind: EditKind::Typing, name: "Typing" };

    /// Returns the record of a step of its own called `name`.
    pub(crate) const fn step(name: &'static str) -> Self {
        Self { kind: EditKind::Other, name }
    }

    /// Returns the record of the rest of the step just recorded, called `name`.
    pub(crate) const fn rest_of(name: &'static str) -> Self {
        Self { kind: EditKind::Continuation, name }
    }
}

/// Returns the entries of `entries`, which holds the newest last, at the positions `range`, counted from the newest;
/// positions past the last are left out.
fn newest_in(entries: &[UndoEntry], range: Range<usize>) -> impl Iterator<Item = &UndoEntry> {
    let end = range.end.min(entries.len());
    let start = range.start.min(end);
    let positions = entries.len().saturating_sub(end)..entries.len().saturating_sub(start);
    entries.get(positions).unwrap_or_default().iter().rev()
}

#[cfg(test)]
#[path = "../tests/unit/undo_history.rs"]
mod tests;
