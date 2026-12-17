//! Finding text in a snapshot: occurrences of a selected text, matching brackets and neighboring words.

use std::ops::Range;

use rustide_text::{ByteOffset, TextSnapshot};

/// The brackets Go to Brace matches, as opening and closing pairs (EDITOR-113).
const BRACKETS: [(char, char); 3] = [('{', '}'), ('(', ')'), ('[', ']')];

/// Returns every place `needle` occurs in `snapshot`, in text order, without overlaps. An empty `needle` occurs nowhere.
pub(crate) fn occurrences(snapshot: &TextSnapshot, needle: &str) -> Vec<Range<ByteOffset>> {
    if needle.is_empty() {
        return Vec::new();
    }
    let text = snapshot.text_in(ByteOffset::default()..snapshot.length()).unwrap_or_default();
    text.match_indices(needle).map(|(start, found)| ByteOffset::new(start)..ByteOffset::new(start.saturating_add(found.len()))).collect()
}

/// Returns the first place `needle` occurs at or after `from`, wrapping around to the start of the text, that `is_free`
/// accepts (EDITOR-097).
pub(crate) fn next_occurrence(
    snapshot: &TextSnapshot,
    needle: &str,
    from: ByteOffset,
    is_free: impl Fn(&Range<ByteOffset>) -> bool,
) -> Option<Range<ByteOffset>> {
    let all = occurrences(snapshot, needle);
    let mut wrapped = all.iter().filter(|found| found.start >= from).chain(all.iter().filter(|found| found.start < from));
    wrapped.find(|found| is_free(found)).cloned()
}

/// Returns where the caret goes to reach the bracket matching the one next to `offset`: past the match when the
/// bracket is after the caret, before the match when it is before it (EDITOR-113). `None` when no bracket is next to
/// the caret or it has no match.
pub(crate) fn matching_bracket(snapshot: &TextSnapshot, offset: ByteOffset) -> Option<ByteOffset> {
    if let Some(after) = snapshot.character_after(offset)
        && let Some((open, close)) = BRACKETS.iter().copied().find(|(open, _)| *open == after)
    {
        let found = scan_forward(snapshot, offset, open, close)?;
        return Some(ByteOffset::new(found.get().saturating_add(close.len_utf8())));
    }
    let before = snapshot.character_before(offset)?;
    let (open, close) = BRACKETS.iter().copied().find(|(_, close)| *close == before)?;
    scan_backward(snapshot, ByteOffset::new(offset.get().saturating_sub(close.len_utf8())), open, close)
}

/// Returns the offset of the `close` that matches the `open` at `offset`.
fn scan_forward(snapshot: &TextSnapshot, offset: ByteOffset, open: char, close: char) -> Option<ByteOffset> {
    let mut depth = 0_usize;
    let mut position = offset.get();
    for character in snapshot.chars_after(offset) {
        if character == open {
            depth = depth.saturating_add(1);
        } else if character == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(ByteOffset::new(position));
            }
        }
        position = position.saturating_add(character.len_utf8());
    }
    None
}

/// Returns the offset of the `open` that matches the `close` at `offset`.
fn scan_backward(snapshot: &TextSnapshot, offset: ByteOffset, open: char, close: char) -> Option<ByteOffset> {
    let mut depth = 1_usize;
    let mut position = offset.get();
    for character in snapshot.chars_before(offset) {
        position = position.saturating_sub(character.len_utf8());
        if character == close {
            depth = depth.saturating_add(1);
        } else if character == open {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(ByteOffset::new(position));
            }
        }
    }
    None
}

/// Returns the word at or just before `offset` and the next word after it, as ranges, for Word Transpose
/// (EDITOR-111). Words are runs of letters, digits and underscores.
pub(crate) fn word_and_next(snapshot: &TextSnapshot, offset: ByteOffset) -> Option<(Range<ByteOffset>, Range<ByteOffset>)> {
    let is_word = |character: char| character.is_alphanumeric() || character == '_';
    let mut first_end = offset.get();
    for character in snapshot.chars_after(offset).take_while(|character| is_word(*character)) {
        first_end = first_end.saturating_add(character.len_utf8());
    }
    let mut first_start = offset.get();
    for character in snapshot.chars_before(offset).take_while(|character| is_word(*character)) {
        first_start = first_start.saturating_sub(character.len_utf8());
    }
    if first_start == first_end {
        return None;
    }
    let mut second_start = first_end;
    for character in snapshot.chars_after(ByteOffset::new(first_end)).take_while(|character| !is_word(*character)) {
        second_start = second_start.saturating_add(character.len_utf8());
    }
    let mut second_end = second_start;
    for character in snapshot.chars_after(ByteOffset::new(second_start)).take_while(|character| is_word(*character)) {
        second_end = second_end.saturating_add(character.len_utf8());
    }
    (second_end > second_start).then(|| (ByteOffset::new(first_start)..ByteOffset::new(first_end), ByteOffset::new(second_start)..ByteOffset::new(second_end)))
}

#[cfg(test)]
#[path = "../tests/unit/text_search.rs"]
mod tests;
