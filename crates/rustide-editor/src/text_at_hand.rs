//! The [`text_at_hand`] and [`place_at_hand`] functions.

use std::{iter, ops::Range};

use rustide_text::{ByteOffset, TextPosition, TextSnapshot};

use crate::word_lengths_around;

/// Returns the text at [`place_at_hand`].
pub fn text_at_hand(text: &TextSnapshot, selected: (TextPosition, TextPosition), maximum_length: usize) -> Option<String> {
    text.text_in(place_at_hand(text, selected, maximum_length)?).ok().map(Into::into)
}

/// Returns where the text is that is selected in `text` between `start` and `end`, or the word at the caret when nothing is, or `None` when there is neither:
/// what a search begins with (FINDFILES-005). The box for it holds one line, so a selection that goes on over several is not taken, and neither is a text of
/// more than `maximum_length` bytes.
pub fn place_at_hand(text: &TextSnapshot, (start, end): (TextPosition, TextPosition), maximum_length: usize) -> Option<Range<ByteOffset>> {
    if start.line != end.line {
        return None;
    }
    let (start, end) = (text.offset_of(start), text.offset_of(end));
    let place = if start < end { start..end } else { word_at(text, start, maximum_length)? };
    (place.end.get().saturating_sub(place.start.get()) <= maximum_length).then_some(place)
}

/// Returns where the word is that `caret` is in, or right behind, if there is one. Of one that is longer than `maximum_length`, only a part is looked at.
fn word_at(text: &TextSnapshot, caret: ByteOffset, maximum_length: usize) -> Option<Range<ByteOffset>> {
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
    Some(start..ByteOffset::new(caret.get().saturating_add(length_after)))
}

#[cfg(test)]
#[path = "../tests/unit/text_at_hand.rs"]
mod tests;
