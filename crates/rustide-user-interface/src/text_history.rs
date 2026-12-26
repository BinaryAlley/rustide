//! The [`TextHistory`], [`HistoryStep`] and [`TakenStep`] types.

use std::{fmt, ops::Range};

use gpui::SharedString;

use crate::UndoDirection;

/// The changes that a user made to a short text which is held as one string, kept so that they can be taken back and made again (UNDOREDO-012): that of a text
/// field, or the line that is typed in a tool window. A document has a history of its own kind.
///
/// It holds no text of its own. Whoever has the text records each change with [`Self::record`], and does to the text what [`Self::take`] returns.
///
/// The forms for debugging leave the texts out, because they can be kept from AI agents (DEBUGRUN-082).
#[derive(Default)]
pub struct TextHistory {
    /// The changes since the history was emptied, oldest first.
    done: Vec<HistoryStep>,
    /// The changes taken back since the last one was made, the one taken back last at the end.
    undone: Vec<HistoryStep>,
}

/// A change of a text: a step of its history.
#[derive(Clone, PartialEq, Eq)]
pub struct HistoryStep {
    /// What the change is called in the lists of steps (UNDOREDO-030).
    pub name: &'static str,
    /// Where the change starts, as a byte offset in the text before and after it.
    pub start: usize,
    /// The text it took away.
    pub removed: String,
    /// The text it put there instead.
    pub inserted: String,
    /// Where the selection started before it.
    pub anchor: usize,
    /// Where the caret was before it.
    pub head: usize,
}

/// What taking a step back, or making it again, does to the text.
#[derive(Clone, PartialEq, Eq)]
pub struct TakenStep<'a> {
    /// The bytes that it replaces.
    pub replaced: Range<usize>,
    /// The text that it puts there.
    pub inserted: &'a str,
    /// Where the selection starts afterwards.
    pub anchor: usize,
    /// Where the caret is afterwards.
    pub head: usize,
}

impl TextHistory {
    /// Forgets every step.
    pub fn clear(&mut self) {
        self.done.clear();
        self.undone.clear();
    }

    /// Returns whether there is no step to take back and none to make again.
    pub const fn is_empty(&self) -> bool {
        self.done.is_empty() && self.undone.is_empty()
    }

    /// Returns the changes that can be taken back, or made again, the next one last.
    pub const fn steps(&self, direction: UndoDirection) -> &[HistoryStep] {
        match direction {
            UndoDirection::Undo => self.done.as_slice(),
            UndoDirection::Redo => self.undone.as_slice(),
        }
    }

    /// Returns the names of the changes at the positions `range`, the one taken back or made again next at 0; positions past the last one are left out.
    pub fn names(&self, direction: UndoDirection, range: Range<usize>) -> Vec<SharedString> {
        self.steps(direction).iter().rev().skip(range.start).take(range.len()).map(|step| step.name.into()).collect()
    }

    /// Keeps `step`, which was just made. The changes taken back before it are gone (UNDOREDO-013).
    pub fn record(&mut self, step: HistoryStep) {
        self.undone.clear();
        self.done.push(step);
    }

    /// Lets the last step put `inserted` where it has put the bytes `replaced`, as an input method does that composes a text anew, and returns whether it has
    /// put exactly those there. The step is gone when the text ends up as it was.
    pub(crate) fn compose(&mut self, replaced: &Range<usize>, inserted: &str) -> bool {
        let Some(composed) = self.done.last_mut().filter(|step| step.start == replaced.start && step.inserted.len() == replaced.len()) else { return false };
        inserted.clone_into(&mut composed.inserted);
        if composed.inserted == composed.removed {
            self.done.pop();
        }
        self.undone.clear();
        true
    }

    /// Takes the next step in `direction` and returns what that does to the text, or `None` when there is no step.
    pub fn take(&mut self, direction: UndoDirection) -> Option<TakenStep<'_>> {
        let (taken_from, put_to) = match direction {
            UndoDirection::Undo => (&mut self.done, &mut self.undone),
            UndoDirection::Redo => (&mut self.undone, &mut self.done),
        };
        put_to.push(taken_from.pop()?);
        put_to.last().map(|step| step.taken(direction))
    }
}

impl HistoryStep {
    /// Returns what taking the step back, or making it again, does.
    fn taken(&self, direction: UndoDirection) -> TakenStep<'_> {
        let end_of = |text: &str| self.start.saturating_add(text.len());
        match direction {
            UndoDirection::Undo => TakenStep { replaced: self.start..end_of(&self.inserted), inserted: &self.removed, anchor: self.anchor, head: self.head },
            UndoDirection::Redo => {
                let end = end_of(&self.inserted);
                TakenStep { replaced: self.start..end_of(&self.removed), inserted: &self.inserted, anchor: end, head: end }
            }
        }
    }
}

impl fmt::Debug for TextHistory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TextHistory").field("done", &self.done.len()).field("undone", &self.undone.len()).finish()
    }
}

impl fmt::Debug for HistoryStep {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("HistoryStep").field("name", &self.name).field("start", &self.start).finish_non_exhaustive()
    }
}

impl fmt::Debug for TakenStep<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TakenStep").field("replaced", &self.replaced).finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_history.rs"]
mod tests;
