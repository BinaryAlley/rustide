//! The [`text_at_hand`] function.

use std::{iter, ops::Range};

use rustide_text::{ByteOffset, TextPosition, TextSnapshot};

use crate::word_lengths_around;

/// Returns what is selected in `text` between `start` and `end`, or the word at the caret when nothing is, or `None` when there is neither: what a search
/// begins with (FINDFILES-005). The box for it holds one line, so a selection that goes on over several is not taken, and neither is a text of more than
/// `maximum_length` bytes.
pub fn text_at_hand(text: &TextSnapshot, (start, end): (TextPosition, TextPosition), maximum_length: usize) -> Option<String> {
    if start.line != end.line {
        return None;
    }
    let (start, end) = (text.offset_of(start), text.offset_of(end));
    if start < end { short_text(text, start..end, maximum_length) } else { word_at(text, start, maximum_length) }
}

/// Returns the word that `caret` is in, or right behind, if there is one that is not longer than `maximum_length`.
fn word_at(text: &TextSnapshot, caret: ByteOffset, maximum_length: usize) -> Option<String> {
    let is_in_word = |character: char| character.is_alphanumeric() || character == '_';
    let before = || text.chars_before(caret).take(maximum_length);
    let (length_before, length_after) = if text.character_after(caret).is_some_and(is_in_word) {
        word_lengths_around(before(), text.chars_after(caret).take(maximum_length))
    } else if text.character_before(caret).is_some_and(is_in_word) {
        word_lengths_around(before(), iter::empty())
    } else {
        return None;
    };
    let start = ByteOffset::new(caret.get().saturating_sub(length_before));
    short_text(text, start..ByteOffset::new(caret.get().saturating_add(length_after)), maximum_length)
}

/// Returns the text in `range`, unless it is longer than `maximum_length`.
fn short_text(text: &TextSnapshot, range: Range<ByteOffset>, maximum_length: usize) -> Option<String> {
    if range.end.get().saturating_sub(range.start.get()) > maximum_length {
        return None;
    }
    text.text_in(range).ok().map(Into::into)
}

#[cfg(test)]
#[path = "../tests/unit/text_at_hand.rs"]
mod tests;
