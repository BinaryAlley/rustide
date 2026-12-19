//! The text that the window "Find and Replace" begins with (FINDFILES-005).

use std::iter;

use rustide_editor::word_lengths_around;
use rustide_text::{ByteOffset, TextPosition, TextSnapshot};

use crate::text_pattern::MAXIMUM_TEXT_LENGTH;

/// Returns what is selected in `text` between `start` and `end`, or the word at the caret when nothing is, or `None` when there is neither. The box holds one
/// line, so a selection that goes on over several is not taken, and neither is one that is too long to search for.
pub(crate) fn text_at_hand(text: &TextSnapshot, (start, end): (TextPosition, TextPosition)) -> Option<String> {
    if start.line != end.line {
        return None;
    }
    let (start, end) = (text.offset_of(start), text.offset_of(end));
    if start < end { searchable(text, start, end) } else { word_at(text, start) }
}

/// Returns the word that `caret` is in, or right behind, if there is one.
fn word_at(text: &TextSnapshot, caret: ByteOffset) -> Option<String> {
    let is_in_word = |character: char| character.is_alphanumeric() || character == '_';
    let before = || text.chars_before(caret).take(MAXIMUM_TEXT_LENGTH);
    let (length_before, length_after) = if text.character_after(caret).is_some_and(is_in_word) {
        word_lengths_around(before(), text.chars_after(caret).take(MAXIMUM_TEXT_LENGTH))
    } else if text.character_before(caret).is_some_and(is_in_word) {
        word_lengths_around(before(), iter::empty())
    } else {
        return None;
    };
    let start = ByteOffset::new(caret.get().saturating_sub(length_before));
    searchable(text, start, ByteOffset::new(caret.get().saturating_add(length_after)))
}

/// Returns the text between `start` and `end`, unless it is too long to search for.
fn searchable(text: &TextSnapshot, start: ByteOffset, end: ByteOffset) -> Option<String> {
    if end.get().saturating_sub(start.get()) > MAXIMUM_TEXT_LENGTH {
        return None;
    }
    text.text_in(start..end).ok().map(Into::into)
}

#[cfg(test)]
#[path = "../tests/unit/text_at_hand.rs"]
mod tests;
