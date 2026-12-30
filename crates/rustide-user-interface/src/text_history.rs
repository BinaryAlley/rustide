//! The [`TextHistory`], [`HistoryStep`] and [`TakenStep`] types.

use std::{fmt, ops::Range};

use gpui::SharedString;

use crate::UndoDirection;

/// The changes that a user made to a short text which is held as one string, kept so that they can be taken back and made again (UNDOREDO-012): that of a text
/// field, or the line that is typed in a tool window. A document has a history of its own kind.
///
/// It holds no text of its own. Whoever has the text records each change with [`Self::record`], or with [`Self::record_typing`] when it was typed, and does to
/// the text what [`Self::take`] returns. Characters typed one after the other are one step, as in a document (EDITOR-069), until another step is recorded or
/// taken, or whoever has the text says with [`Self::end_typing`] that the caret was moved.
///
/// The forms for debugging leave the texts out, because they can be kept from AI agents (DEBUGRUN-082).
#[derive(Default)]
pub struct TextHistory {
    /// The changes since the history was emptied, oldest first.
    done: Vec<HistoryStep>,
    /// The changes taken back since the last one was made, the one taken back last at the end.
    undone: Vec<HistoryStep>,
    /// Whether the last step was made by typing and the next character typed joins it.
    is_typing: bool,
    /// How often the steps have changed ([`Self::version`]).
    version: u64,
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
        self.note_change(false);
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

    /// Returns a number that differs each time the steps do, also when there are as many of them as before, as when typing goes on in the newest one. A list of
    /// steps that is open closes when it changes (UNDOREDO-028).
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Keeps `step`, which was just made. The changes taken back before it are gone (UNDOREDO-013).
    pub fn record(&mut self, step: HistoryStep) {
        self.undone.clear();
        self.done.push(step);
        self.note_change(false);
    }

    /// Keeps `step`, which was just typed, as [`Self::record`] does. A single character that follows on what was typed before it joins that step. Several
    /// characters at once and a line break are a step of their own.
    pub fn record_typing(&mut self, step: HistoryStep) {
        if !is_one_typed_character(&step.inserted) {
            self.record(step);
            return;
        }
        let is_joined = self.is_typing && step.removed.is_empty();
        match self.done.last_mut().filter(|last| is_joined && last.start.saturating_add(last.inserted.len()) == step.start) {
            Some(last) => last.inserted.push_str(&step.inserted),
            None => self.done.push(step),
        }
        self.undone.clear();
        self.note_change(true);
    }

    /// Lets the next character typed start a step of its own, because the caret was moved or something else was selected.
    pub const fn end_typing(&mut self) {
        self.is_typing = false;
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
        self.note_change(false);
        true
    }

    /// Takes the next step in `direction` and returns what that does to the text, or `None` when there is no step.
    pub fn take(&mut self, direction: UndoDirection) -> Option<TakenStep<'_>> {
        let (taken_from, put_to) = match direction {
            UndoDirection::Undo => (&mut self.done, &mut self.undone),
            UndoDirection::Redo => (&mut self.undone, &mut self.done),
        };
        put_to.push(taken_from.pop()?);
        self.is_typing = false;
        self.version = self.version.wrapping_add(1);
        put_to.last().map(|step| step.taken(direction))
    }

    /// Takes note that the steps have changed, and of whether the next character typed joins the last one.
    const fn note_change(&mut self, is_typing: bool) {
        self.is_typing = is_typing;
        self.version = self.version.wrapping_add(1);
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

/// Returns whether `text` is a single character that typing puts into a line.
fn is_one_typed_character(text: &str) -> bool {
    let mut characters = text.chars();
    characters.next().is_some_and(|character| !matches!(character, '\n' | '\r')) && characters.next().is_none()
}

impl fmt::Debug for TextHistory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TextHistory").field("done", &self.done.len()).field("undone", &self.undone.len()).finish_non_exhaustive()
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
