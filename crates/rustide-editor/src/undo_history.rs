//! The [`UndoHistory`] type.

use rustide_text::TextEdit;

use crate::{SavePoint, Selections};

/// The changes that can be undone and redone. Each entry is one user action, such as typing a run of characters,
/// and may hold several steps; undoing applies their inverses in reverse order.
#[derive(Debug, Clone, Default)]
pub(crate) struct UndoHistory {
    /// The actions that can be undone, oldest first.
    undo: Vec<UndoEntry>,
    /// The actions that can be redone, most recently undone last.
    redo: Vec<UndoEntry>,
    /// The number the next entry gets.
    next_id: u64,
    /// Whether the next typing may join the newest entry; caret movement ends a run of typing.
    can_merge: bool,
    /// The newest entry when the document was saved: the document is unmodified while it is the newest again.
    saved: Option<u64>,
}

impl UndoHistory {
    /// Records `step`, made by an action of `kind`; typing that follows typing joins its entry, and so does the rest of
    /// an action (`EditKind::Continuation`).
    pub(crate) fn record(&mut self, step: UndoStep, kind: EditKind) {
        self.redo.clear();
        let can_join = match kind {
            EditKind::Typing => self.can_merge,
            EditKind::Continuation => true,
            EditKind::Other => false,
        };
        let saved = self.saved;
        let joins = |last: &UndoEntry| (kind == EditKind::Continuation || last.kind == EditKind::Typing) && Some(last.id) != saved;
        if let Some(last) = self.undo.last_mut().filter(|last| can_join && joins(last) && last.after == step.before) {
            last.after = step.after.clone();
            last.steps.push(step);
            return;
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.undo.push(UndoEntry { id, kind, before: step.before.clone(), after: step.after.clone(), steps: vec![step] });
        self.can_merge = kind == EditKind::Typing;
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
        self.can_merge = false;
    }

    /// Records that the document was saved as it is now.
    pub(crate) fn mark_saved(&mut self) {
        self.mark_saved_at(self.save_point());
    }

    /// Returns whether the document differs from when it was last saved or opened.
    pub(crate) fn is_modified(&self) -> bool {
        self.undo.last().map(|entry| entry.id) != self.saved
    }

    /// Returns whether there is an action to undo.
    pub(crate) const fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Returns whether there is an action to redo.
    pub(crate) const fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// One user action.
#[derive(Debug, Clone)]
pub(crate) struct UndoEntry {
    /// The entry's number.
    id: u64,
    /// What made it.
    kind: EditKind,
    /// The selections before the action.
    pub(crate) before: Selections,
    /// The selections after the action.
    pub(crate) after: Selections,
    /// The changes, in the order they were made.
    pub(crate) steps: Vec<UndoStep>,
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
    /// Anything else: deleting, pasting, indenting, a new line.
    Other,
    /// The second change of the action whose change was recorded just before, such as the indentation Enter writes
    /// once the line is broken: it always joins that action's entry.
    Continuation,
}

#[cfg(test)]
#[path = "../tests/unit/undo_history.rs"]
mod tests;
