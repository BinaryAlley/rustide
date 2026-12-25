//! The [`TypingMode`] type, and what is typed over while overwriting.

use std::ops::Range;

use rustide_text::{ByteOffset, TextEdit, TextSnapshot, TextVersion};

use crate::{EditorError, EditorModel, Selection, Selections, caret_navigation::next_boundary, undo_history::EditRecord};

/// What a typed character does to the one behind the caret (OVERWRITE-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TypingMode {
    /// It pushes the character away.
    #[default]
    Inserting,
    /// It takes the place of the character.
    Overwriting,
}

impl TypingMode {
    /// Returns the other mode.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Inserting => Self::Overwriting,
            Self::Overwriting => Self::Inserting,
        }
    }
}

impl EditorModel {
    /// Returns the character that one typed at `selection` takes the place of, or `None` when typing there only inserts: while the model inserts, with
    /// something selected, and at the end of a line (OVERWRITE-010, OVERWRITE-011).
    pub fn overwritten_by_typing(&self, selection: Selection) -> Option<Range<ByteOffset>> {
        if self.typing_mode() == TypingMode::Inserting || !selection.is_empty() {
            return None;
        }
        let end = character_end_in_line(&self.snapshot(), selection.head);
        (end > selection.head).then_some(selection.head..end)
    }

    /// Returns where the characters end that `text`, put in at `offset`, takes the place of when it goes over as many as it has: at the end of the line at
    /// the latest (OVERWRITE-015).
    pub fn end_overwritten_by(&self, offset: ByteOffset, text: &str) -> ByteOffset {
        let (snapshot, put_in) = (self.snapshot(), TextSnapshot::new(text, TextVersion::default()));
        let (mut end, mut passed) = (offset, ByteOffset::default());
        while passed < put_in.length() {
            passed = next_boundary(&put_in, passed);
            end = character_end_in_line(&snapshot, end);
        }
        end
    }

    /// Puts `text` in the place of what an input method composed at several carets, each of `composed`, and leaves a caret behind each, as one step to undo.
    /// While overwriting, it takes the place of as many characters behind that as it has too, but of nothing at the next caret (OVERWRITE-011, OVERWRITE-015).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn replace_composed(&mut self, composed: &Selections, text: &str) -> Result<(), EditorError> {
        let text = self.line_ending().apply_to(text);
        let next_starts = composed.all().skip(1).map(|next| next.start()).chain([self.snapshot().length()]);
        let (mut edits, mut carets) = (Vec::with_capacity(composed.count()), Vec::with_capacity(composed.count()));
        let (mut removed, mut inserted) = (0_usize, 0_usize);
        for (range, next_start) in composed.all().map(|selection| selection.range()).zip(next_starts) {
            let end = match self.typing_mode() {
                TypingMode::Inserting => range.end,
                TypingMode::Overwriting => self.end_overwritten_by(range.end, &text).min(next_start),
            };
            inserted = inserted.saturating_add(text.len());
            carets.push(Selection::caret(ByteOffset::new(range.start.get().saturating_add(inserted).saturating_sub(removed))));
            removed = removed.saturating_add(end.get().saturating_sub(range.start.get()));
            edits.push(TextEdit::new(range.start..end, text.clone()));
        }
        let after = Selections::from_selections(carets, composed.primary_index());
        self.apply_edits(edits, EditRecord::step("Typing"), |_| after)
    }
}

/// Returns where the character at `offset` ends, or `offset` at the end of a line.
fn character_end_in_line(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    match snapshot.character_after(offset) {
        None | Some('\n' | '\r') => offset,
        Some(_) => next_boundary(snapshot, offset),
    }
}

#[cfg(test)]
#[path = "../tests/unit/typing_mode.rs"]
mod tests;
