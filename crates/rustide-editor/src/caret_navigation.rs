//! Where caret movements land in a text, and the visual columns that up and down keep.

use std::ops::Range;

use rustide_syntax::Classification;
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{
    ClassificationMap, LineLayout, VersionedSpan,
    caret_steps::{
        character_length_after, character_length_before, indentation_length, word_deletion_length_after, word_deletion_length_before, word_step_after,
        word_step_before,
    },
    completion_matching::word_starts,
    visual_columns::{offset_at_column, text_columns},
    word_lengths::{CharacterClass, class_of, word_lengths_around},
};

/// Returns the offset one character before `offset`, treating a CRLF line break as one character.
pub(crate) fn previous_boundary(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_sub(character_length_before(snapshot.chars_before(offset))))
}

/// Returns the offset one character after `offset`, treating a CRLF line break as one character.
pub(crate) fn next_boundary(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_add(character_length_after(snapshot.chars_after(offset))))
}

/// Returns the start of the word to the right of `offset`: past the rest of the word or punctuation run, then past
/// spaces. At the end of a line it is the start of the next line.
pub(crate) fn word_right(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_add(word_step_after(snapshot.chars_after(offset))))
}

/// Returns where the text ends that Ctrl+Delete deletes from `offset` on: the start of the word to the right, on the next
/// line when `offset` is at the end of its line. Of several signs, each that `classifications` say is one of the language goes by itself (EDITOR-065).
pub(crate) fn word_deletion_end(snapshot: &TextSnapshot, offset: ByteOffset, classifications: &ClassificationMap) -> ByteOffset {
    let end = ByteOffset::new(offset.get().saturating_add(word_deletion_length_after(snapshot.chars_after(offset))));
    let Some(first) = snapshot.character_after(offset).filter(|character| class_of(*character) == CharacterClass::Punctuation) else { return end };
    let signs_length = snapshot.text_in(offset..end).map_or(0, |deleted| deleted.trim_end().len());
    let signs = offset..ByteOffset::new(offset.get().saturating_add(signs_length));
    let sign_end = first_sign_end(snapshot, &signs, first.len_utf8(), classifications);
    // The spaces behind the signs go with the last one only.
    if sign_end < signs.end { sign_end } else { end }
}

/// Returns where the text starts that Ctrl+Backspace deletes back from `offset`: the start of the word to the left, on the line before when `offset` is at the
/// start of its line. Of several signs, each that `classifications` say is one of the language goes by itself (EDITOR-065).
pub(crate) fn word_deletion_start(snapshot: &TextSnapshot, offset: ByteOffset, classifications: &ClassificationMap) -> ByteOffset {
    let start = ByteOffset::new(offset.get().saturating_sub(word_deletion_length_before(snapshot.chars_before(offset))));
    let Ok(deleted) = snapshot.text_in(start..offset) else { return start };
    let word = deleted.trim_end();
    let Some(last) = word.chars().next_back().filter(|character| class_of(*character) == CharacterClass::Punctuation) else { return start };
    let signs = start..ByteOffset::new(start.get().saturating_add(word.len()));
    last_sign_start(snapshot, &signs, last.len_utf8(), classifications)
}

/// Returns the start of the word to the left of `offset`: back past spaces, then past the word or punctuation run. At
/// the start of a line it is the end of the line before.
pub(crate) fn word_left(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_sub(word_step_before(snapshot.chars_before(offset))))
}

/// Returns the run of word, punctuation or space characters around `offset` on its line, as double-clicking selects.
pub(crate) fn word_around(snapshot: &TextSnapshot, offset: ByteOffset) -> (ByteOffset, ByteOffset) {
    let (before, after) = word_lengths_around(snapshot.chars_before(offset), snapshot.chars_after(offset));
    (ByteOffset::new(offset.get().saturating_sub(before)), ByteOffset::new(offset.get().saturating_add(after)))
}

/// Returns the part of the name around `offset` that the character after `offset` is in, or the last part at the end of the line. A name is divided as the
/// completion list does it, and characters between two parts, such as `_`, are a run of their own. Spaces and punctuation have no parts (EDITOR-060).
pub(crate) fn word_part_around(snapshot: &TextSnapshot, offset: ByteOffset) -> (ByteOffset, ByteOffset) {
    let (start, end) = word_around(snapshot, offset);
    let Ok(word) = snapshot.text_in(start..end) else { return (start, end) };
    let (places, characters): (Vec<usize>, Vec<char>) = word.char_indices().unzip();
    let pointed = places.partition_point(|place| start.get().saturating_add(*place) <= offset.get()).saturating_sub(1);
    let starts = word_starts(&characters);
    let is_in_part = |index: usize| characters.get(index).is_some_and(|character| character.is_alphanumeric());
    let is_edge = |index: usize| is_in_part(index) != is_in_part(index.saturating_sub(1)) || starts.binary_search(&index).is_ok();
    let first = (1..=pointed).rev().find(|index| is_edge(*index)).unwrap_or_default();
    let after = (pointed.saturating_add(1)..characters.len()).find(|index| is_edge(*index));
    let place_of = |index: usize| places.get(index).map_or(end, |place| ByteOffset::new(start.get().saturating_add(*place)));
    (place_of(first), after.map_or(end, place_of))
}

/// Returns the first character on `line` that is not a space, or the line's end when it has none.
pub(crate) fn first_non_space(snapshot: &TextSnapshot, line: LineIndex) -> ByteOffset {
    let start = snapshot.line_start(line).unwrap_or_default();
    ByteOffset::new(start.get().saturating_add(snapshot.line_text(line).map_or(0, |text| indentation_length(text.chars()))))
}

/// Returns the visual column of `offset` on its line: characters before it, with tabs reaching the next tab stop. `layout` is that of the line.
pub fn visual_column<'names>(snapshot: &TextSnapshot, offset: ByteOffset, layout: impl Into<LineLayout<'names>>) -> usize {
    let line = snapshot.line_of(offset);
    let start = snapshot.line_start(line).unwrap_or_default();
    snapshot.text_in(start..snapshot.floor_to_character(offset).max(start)).map_or(0, |before| text_columns(&before, layout))
}

/// Returns the offset on `line` closest to visual column `column`, not past the line's end. `layout` is that of the line.
pub fn offset_at_visual_column<'names>(snapshot: &TextSnapshot, line: LineIndex, column: usize, layout: impl Into<LineLayout<'names>>) -> ByteOffset {
    let start = snapshot.line_start(line).unwrap_or_default();
    let Some(text) = snapshot.line_text(line) else { return start };
    ByteOffset::new(start.get().saturating_add(offset_at_column(&text, column, layout)))
}

/// Returns where the first of `signs`, a run of signs on one line whose first character has `length` bytes, ends: a sign of the language ends by itself, and
/// other signs go on to the next one of the language.
fn first_sign_end(snapshot: &TextSnapshot, signs: &Range<ByteOffset>, length: usize, classifications: &ClassificationMap) -> ByteOffset {
    let line = snapshot.line_of(signs.start);
    let line_start = snapshot.line_start(line).unwrap_or_default().get();
    let first = signs.start.get().saturating_sub(line_start);
    let run_end = signs.end.get().saturating_sub(line_start);
    let spans = classifications.spans_on_line(line);
    let behind = spans.get(spans.partition_point(|span| span.range.end.get() <= first)..).unwrap_or_default();
    let sign = behind.first().filter(|span| span.range.start.get() <= first).and_then(|span| code_sign(span, first..first.saturating_add(length)));
    let end = sign.map_or_else(
        || {
            let next = behind.iter().take_while(|span| span.range.start.get() < run_end).find(|span| is_code_sign(span));
            next.map_or(run_end, |span| span.range.start.get())
        },
        |sign| sign.end,
    );
    ByteOffset::new(line_start.saturating_add(end.min(run_end)))
}

/// Returns where the last of `signs`, a run of signs on one line whose last character has `length` bytes, starts, as [`first_sign_end`] tells where the first
/// one ends.
fn last_sign_start(snapshot: &TextSnapshot, signs: &Range<ByteOffset>, length: usize, classifications: &ClassificationMap) -> ByteOffset {
    let line = snapshot.line_of(signs.start);
    let line_start = snapshot.line_start(line).unwrap_or_default().get();
    let run_start = signs.start.get().saturating_sub(line_start);
    let run_end = signs.end.get().saturating_sub(line_start);
    let last = run_end.saturating_sub(length);
    let spans = classifications.spans_on_line(line);
    let index = spans.partition_point(|span| span.range.end.get() <= last);
    let sign = spans.get(index).filter(|span| span.range.start.get() <= last).and_then(|span| code_sign(span, last..run_end));
    let start = sign.map_or_else(
        || {
            let before = spans.get(..index).unwrap_or_default().iter().rev();
            before.take_while(|span| span.range.end.get() > run_start).find(|span| is_code_sign(span)).map_or(run_start, |span| span.range.end.get())
        },
        |sign| sign.start,
    );
    ByteOffset::new(line_start.saturating_add(start.max(run_start)))
}

/// Returns the sign of the language that the character at `character` belongs to, which `span` is about: a bracket or another punctuation mark is one alone,
/// and an operator is one as a whole. There is none in anything else, such as a comment or a string.
fn code_sign(span: &VersionedSpan, character: Range<usize>) -> Option<Range<usize>> {
    if span.classification == Classification::PUNCTUATION { Some(character) } else { is_code_sign(span).then(|| span.range.start.get()..span.range.end.get()) }
}

/// Returns whether `span` is about signs of the language.
fn is_code_sign(span: &VersionedSpan) -> bool {
    span.classification == Classification::PUNCTUATION || span.classification == Classification::OPERATOR
}

#[cfg(test)]
#[path = "../tests/unit/caret_navigation.rs"]
mod tests;
