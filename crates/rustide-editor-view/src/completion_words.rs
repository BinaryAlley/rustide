//! The words that a completion list completes: the one at the main caret, and the same one at every other caret (COMPLETION-184).

use std::ops::Range;

use gpui::App;
use rustide_editor::EditorModel;
use rustide_text::{Bias, ByteOffset, TextEdit, TextSnapshot, TextVersion};
use rustide_user_interface::SettingsRegistry;

use crate::completion_settings::SHOW_AFTER_DELETING;

/// Where the word being completed starts, in the text at a version: moved forward as the text changes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WordStart {
    /// The start's offset.
    pub(crate) offset: ByteOffset,
    /// The version of the text the offset refers to.
    pub(crate) version: TextVersion,
}

/// The words at the carets, which all have the same text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompletedWords {
    /// The word at every caret, in the order of the text.
    pub(crate) ranges: Vec<Range<ByteOffset>>,
    /// The one at the main caret.
    pub(crate) main: Range<ByteOffset>,
}

impl CompletedWords {
    /// Returns the words at the carets of `model` when the one at the main caret started at `word`; `None` when the text just before that was edited since, a
    /// caret is not in its word or selects text, or the words differ (COMPLETION-045, COMPLETION-070, COMPLETION-184).
    pub(crate) fn at_carets(model: &EditorModel, word: WordStart) -> Option<Self> {
        if is_joined_before(&model.edits_since(word.version).ok()?, word.offset) {
            return None;
        }
        let snapshot = model.snapshot();
        let start = model.map_offset(word.offset, word.version, Bias::Left).ok()?;
        let main = start..word_end_after(&snapshot, start);
        let selection = model.selection();
        if !selection.is_empty() || selection.head < main.start || main.end < selection.head {
            return None;
        }
        if model.selections().is_single() {
            return Some(Self { ranges: vec![main.clone()], main });
        }
        let text = snapshot.text_in(main.clone()).ok()?;
        let mut ranges: Vec<Range<ByteOffset>> = Vec::with_capacity(model.selections().count());
        for other in model.selections().all() {
            let other_start = word_start_before(&snapshot, other.head);
            let range = other_start..word_end_after(&snapshot, other_start);
            let is_apart = ranges.last().is_none_or(|last| last.start < range.start && last.end <= range.start);
            let is_same = other.is_empty() && snapshot.text_in(range.clone()).is_ok_and(|found| found == text);
            if !is_apart || !is_same {
                return None;
            }
            ranges.push(range);
        }
        Some(Self { ranges, main })
    }
}

/// Returns whether one of `edits`, which are in order, has changed the text just before `offset` together with that behind it, so that a word that began there
/// does not any more.
pub(crate) fn is_joined_before(edits: &[TextEdit], offset: ByteOffset) -> bool {
    let first = edits.partition_point(|edit| edit.range.end < offset);
    edits.get(first).is_some_and(|edit| edit.range.start < offset)
}

/// Returns whether a list opens when `character` is typed behind `previous` while none is open: when it is no part of a name, or begins one (COMPLETION-001,
/// COMPLETION-002).
pub fn opens_after_typing(character: char, previous: Option<char>) -> bool {
    !is_name_character(character) || !previous.is_some_and(is_name_character)
}

/// Returns whether a list opens when a character was deleted at `caret` while none is open: when the user wants that and the caret is beside or in a word of
/// `snapshot` (COMPLETION-012).
pub fn opens_after_deleting(snapshot: &TextSnapshot, caret: ByteOffset, app: &App) -> bool {
    SettingsRegistry::get(app, &SHOW_AFTER_DELETING) && word_start_before(snapshot, caret) != word_end_after(snapshot, caret)
}

/// Returns whether `character` can be part of a name, so typing it filters the list rather than committing it.
pub fn is_name_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Returns where the word that ends at `caret` starts.
pub fn word_start_before(snapshot: &TextSnapshot, caret: ByteOffset) -> ByteOffset {
    let length: usize = snapshot.chars_before(caret).take_while(|character| is_name_character(*character)).map(char::len_utf8).sum();
    ByteOffset::new(caret.get().saturating_sub(length))
}

/// Returns where the word that starts at `start` ends.
pub fn word_end_after(snapshot: &TextSnapshot, start: ByteOffset) -> ByteOffset {
    let length: usize = snapshot.chars_after(start).take_while(|character| is_name_character(*character)).map(char::len_utf8).sum();
    ByteOffset::new(start.get().saturating_add(length))
}

#[cfg(test)]
#[path = "../tests/unit/completion_words.rs"]
mod tests;
