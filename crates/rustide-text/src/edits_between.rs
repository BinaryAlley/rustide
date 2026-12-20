//! Working out the edits that make one text into another.

use std::ops::Range;

use crate::{ByteOffset, LineComparison, LineIndex, TextEdit, TextSnapshot};

/// Returns the edits that make `old` into `new`, which `comparison` has beside each other as left and right. They are in order and do not overlap, and replace
/// only what differs, line breaks included, so that whatever stands on unchanged text stays there. Where lines are only added, the edit is right before the
/// line that follows them.
pub fn edits_between(old: &TextSnapshot, new: &TextSnapshot, comparison: &LineComparison) -> Vec<TextEdit> {
    let mut edits = Vec::new();
    let (mut old_start, mut new_start) = (ByteOffset::default(), ByteOffset::default());
    for row in comparison.rows().iter().filter(|row| row.is_equal) {
        // A line that is equal has only its text in common, not what is between it and the last one that was equal.
        let (Some((old_line_start, old_line_end)), Some((new_line_start, new_line_end))) = (span_of(old, row.left), span_of(new, row.right)) else { continue };
        edits.extend(smallest_edit(old, old_start..old_line_start, new, new_start..new_line_start));
        (old_start, new_start) = (old_line_end, new_line_end);
    }
    edits.extend(smallest_edit(old, old_start..old.length(), new, new_start..new.length()));
    edits
}

/// Returns where `line` of `text` starts and where it ends without its line break.
fn span_of(text: &TextSnapshot, line: Option<LineIndex>) -> Option<(ByteOffset, ByteOffset)> {
    let line = line?;
    text.line_start(line).zip(text.line_end(line))
}

/// Returns the edit that makes the part `old_range` of `old` into the part `new_range` of `new`, without what both begin or end with, or `None` when they are
/// equal.
fn smallest_edit(old: &TextSnapshot, old_range: Range<ByteOffset>, new: &TextSnapshot, new_range: Range<ByteOffset>) -> Option<TextEdit> {
    let (old_text, new_text) = (old.text_in(old_range.clone()).ok()?, new.text_in(new_range).ok()?);
    if old_text == new_text {
        return None;
    }
    let beginning: usize = old_text.chars().zip(new_text.chars()).take_while(|(one, other)| one == other).map(|(character, _)| character.len_utf8()).sum();
    let (old_rest, new_rest) = (old_text.get(beginning..)?, new_text.get(beginning..)?);
    let ending: usize =
        old_rest.chars().rev().zip(new_rest.chars().rev()).take_while(|(one, other)| one == other).map(|(character, _)| character.len_utf8()).sum();
    let start = old_range.start.get() + beginning;
    let end = old_range.end.get() - ending;
    Some(TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), new_rest.get(..new_rest.len() - ending)?.to_owned()))
}

#[cfg(test)]
#[path = "../tests/unit/edits_between.rs"]
mod tests;
