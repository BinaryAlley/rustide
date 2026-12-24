//! The [`TypingMode`] type, and what is typed over while overwriting.

use std::ops::Range;

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::{EditorModel, Selection, caret_navigation::next_boundary};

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

    /// Returns the short name the bottom bar shows (OVERWRITE-030).
    pub const fn short_name(self) -> &'static str {
        match self {
            Self::Inserting => "INS",
            Self::Overwriting => "OVR",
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
