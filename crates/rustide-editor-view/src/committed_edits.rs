//! What a committed item puts into the text as it is now, worked out from the edits that the language gave for the text its list was made for
//! (COMPLETION-183 to COMPLETION-185).

use std::{mem, ops::Range};

use rustide_editor::EditorModel;
use rustide_language::CompletionCommit;
use rustide_text::{Bias, ByteOffset, LineEnding, TextEdit, TextSnapshot, TextVersion};

use crate::{completion_words::is_joined_before, using_directives::place_among_directives};

/// What a list was made for.
#[derive(Debug, Clone)]
pub(crate) struct ListOrigin {
    /// The text that the list was asked for.
    pub(crate) text: TextSnapshot,
    /// The word in it that the list completes.
    pub(crate) span: Range<ByteOffset>,
}

/// The words that an item was committed over.
#[derive(Debug, Clone)]
pub(crate) struct CommittedWords {
    /// The version of the text that has them.
    pub(crate) version: TextVersion,
    /// The word at every caret, in the order of the text.
    pub(crate) ranges: Vec<Range<ByteOffset>>,
    /// What each of them was.
    pub(crate) text: String,
}

impl CommittedWords {
    /// Returns where the words are in the text of `model`, without those that were changed or taken away since.
    pub(crate) fn places_in(&self, model: &EditorModel) -> Vec<WordPlace> {
        let Ok(changes) = model.edits_since(self.version) else { return Vec::new() };
        let snapshot = model.snapshot();
        let place_of = |word: &Range<ByteOffset>| {
            let at = |offset: ByteOffset, bias: Bias| model.map_offset(offset, self.version, bias).ok();
            // What was typed at the start of a word is before it. An empty word has everything that was typed there behind it.
            let start = at(word.start, if word.is_empty() { Bias::Left } else { Bias::Right })?;
            let end = at(word.end, Bias::Left)?.max(start);
            let typed_end = at(word.end, Bias::Right)?.max(end);
            let is_there =
                if word.is_empty() { !is_joined_before(&changes, word.start) } else { snapshot.text_in(start..end).is_ok_and(|text| text == self.text) };
            is_there.then_some(WordPlace { start, end, typed_end, end_after: end })
        };
        self.ranges.iter().filter_map(place_of).collect()
    }
}

/// Where a word is over which an item was committed, with what was typed right behind it since.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WordPlace {
    /// Where the word starts.
    start: ByteOffset,
    /// Where it ends, and what was typed behind it starts.
    end: ByteOffset,
    /// Where what was typed behind it ends.
    typed_end: ByteOffset,
    /// Where what was typed behind it starts once the edits were made.
    end_after: ByteOffset,
}

/// The edits that put an item into the text as it is now.
#[derive(Debug)]
pub(crate) struct CommittedEdits {
    /// The edits, in order.
    edits: Vec<TextEdit>,
    /// Where places go that are beside the words.
    moved: MovedPlaces,
    /// The words that get the item, in the order of the text.
    words: Vec<WordPlace>,
}

impl CommittedEdits {
    /// Works out what `commit`, for a list with `origin`, makes of the text of `model`: its text at each of `words`, which were the same when the item was
    /// committed, and its other edits once. When `goes_to_caret`, what was typed behind a word goes to the caret that the item asks for, and otherwise behind
    /// the item. Returns `None` when the edits do not fit the text.
    pub(crate) fn new(commit: &CompletionCommit, origin: &ListOrigin, words: Vec<WordPlace>, goes_to_caret: bool, model: &EditorModel) -> Option<Self> {
        let (item, others) = split_edits(commit, origin, model.line_ending(), goes_to_caret)?;
        let snapshot = model.snapshot();
        let mut placed: Vec<(TextEdit, Option<usize>)> = moved_edits(others, origin, model)?.into_iter().map(|edit| (edit, None)).collect();
        let mut words = if item.is_some() { words } else { Vec::new() };
        if let Some(item) = &item {
            for (index, word) in words.iter().enumerate() {
                let start = ByteOffset::new(word.start.get().checked_sub(item.replaced_before.len())?);
                let end = ByteOffset::new(word.typed_end.get().saturating_add(item.replaced_behind.len()));
                let is_as_it_was =
                    snapshot.text_in(start..word.start).ok()? == item.replaced_before && snapshot.text_in(word.typed_end..end).ok()? == item.replaced_behind;
                if !is_as_it_was {
                    return None;
                }
                placed.push((TextEdit::new(start..word.end, item.before_caret.clone()), Some(index)));
                if word.typed_end < end || !item.behind_caret.is_empty() {
                    placed.push((TextEdit::new(word.typed_end..end, item.behind_caret.clone()), None));
                }
            }
        }
        placed.sort_by_key(|(edit, _)| edit.range.start);
        let (edits, indices): (Vec<TextEdit>, Vec<Option<usize>>) = placed.into_iter().unzip();
        let moved = MovedPlaces::new(&edits);
        for (index, (_, end)) in indices.iter().zip(&moved.0) {
            if let Some(word) = index.and_then(|index| words.get_mut(index)) {
                word.end_after = *end;
            }
        }
        Some(Self { edits, moved, words })
    }

    /// Takes the edits, which are in order, for making them.
    pub(crate) fn take_edits(&mut self) -> Vec<TextEdit> {
        mem::take(&mut self.edits)
    }

    /// Returns where `offset`, an end of a selection, goes: beside the same text as before, and in a word behind what replaces it, or at its caret.
    pub(crate) fn place(&self, offset: ByteOffset) -> ByteOffset {
        let index = self.words.partition_point(|word| word.typed_end < offset);
        let word = self.words.get(index).filter(|word| word.start < offset || (word.start == offset && word.start == word.end));
        match word {
            Some(word) => ByteOffset::new(word.end_after.get().saturating_add(offset.get().saturating_sub(word.end.get()))),
            None => self.moved.after(offset),
        }
    }
}

/// Where the places of a text go when edits are made in it.
#[derive(Debug)]
pub(crate) struct MovedPlaces(Vec<(Range<ByteOffset>, ByteOffset)>);

impl MovedPlaces {
    /// Returns where places go when `edits` are made, which are in order.
    pub(crate) fn new(edits: &[TextEdit]) -> Self {
        let (mut added, mut removed) = (0_usize, 0_usize);
        let end_after = |edit: &TextEdit| {
            added = added.saturating_add(edit.text.len());
            removed = removed.saturating_add(edit.range.end.get().saturating_sub(edit.range.start.get()));
            (edit.range.clone(), ByteOffset::new(edit.range.end.get().saturating_add(added).saturating_sub(removed)))
        };
        Self(edits.iter().map(end_after).collect())
    }

    /// Returns where `offset` is after the edits: beside the same text as before, and behind the new text of an edit that ends there or that it was inside of.
    pub(crate) fn after(&self, offset: ByteOffset) -> ByteOffset {
        let passed = self.0.partition_point(|(range, _)| range.start < offset || range.end == offset);
        match passed.checked_sub(1).and_then(|last| self.0.get(last)) {
            Some((range, end)) => ByteOffset::new(end.get().saturating_add(offset.get().saturating_sub(range.end.get()))),
            None => offset,
        }
    }
}

/// What an item puts in the place of the word.
#[derive(Debug, PartialEq, Eq)]
struct ItemText {
    /// The text up to the caret that the item asks for, or all of it.
    before_caret: String,
    /// The text behind that caret.
    behind_caret: String,
    /// What is replaced too right before the word.
    replaced_before: String,
    /// What is replaced too right behind the word.
    replaced_behind: String,
}

/// Returns what the edits of `commit` put in the place of the word of `origin`, with the line breaks `line_ending`, or `None` when they leave the word alone;
/// and the edits beside it. When `has_caret`, the text is divided at the caret that the commit asks for. Returns `None` when the edits are for another text or
/// not in order.
fn split_edits(commit: &CompletionCommit, origin: &ListOrigin, line_ending: LineEnding, has_caret: bool) -> Option<(Option<ItemText>, Vec<TextEdit>)> {
    let (edits, span) = (&commit.edits, &origin.span);
    if commit.version != origin.text.version() {
        return None;
    }
    let mut previous_end = ByteOffset::default();
    for edit in edits {
        let is_in_order = previous_end <= edit.range.start && edit.range.start <= edit.range.end;
        if !is_in_order || origin.text.text_in(edit.range.clone()).is_err() {
            return None;
        }
        previous_end = edit.range.end;
    }
    let with_breaks = |edit: &TextEdit| TextEdit::new(edit.range.clone(), line_ending.apply_to(&edit.text));
    let covers = |edit: &TextEdit| edit.range.start <= span.start && span.end <= edit.range.end;
    let touches = |edit: &TextEdit| edit.range.start <= span.end && span.start <= edit.range.end;
    let covering = edits.iter().rposition(covers);
    let Some((first, last)) = covering.or_else(|| edits.iter().position(touches)).zip(covering.or_else(|| edits.iter().rposition(touches))) else {
        return Some((None, edits.iter().map(with_breaks).collect()));
    };
    let caret = commit.caret.filter(|_| has_caret);
    let moved = MovedPlaces::new(edits);
    let holds_caret = |(edit, (_, end)): (&TextEdit, &(Range<ByteOffset>, ByteOffset))| {
        caret.is_some_and(|caret| caret <= *end && end.get().saturating_sub(edit.text.len()) <= caret.get())
    };
    // The caret may be in a part of the item that the language gives as an edit of its own, further behind.
    let last = edits.iter().zip(&moved.0).rposition(holds_caret).map_or(last, |holder| holder.max(last));
    let of_item = edits.get(first..=last)?;
    let range = of_item.first()?.range.start.min(span.start)..of_item.last()?.range.end.max(span.end);
    let mut text = String::new();
    let mut taken = range.start;
    for edit in of_item {
        text.push_str(&origin.text.text_in(taken..edit.range.start).ok()?);
        text.push_str(&edit.text);
        taken = edit.range.end;
    }
    text.push_str(&origin.text.text_in(taken..range.end).ok()?);
    let start_after = match first.checked_sub(1).and_then(|before| moved.0.get(before)) {
        Some((before, end)) => end.get().saturating_add(range.start.get().saturating_sub(before.end.get())),
        None => range.start.get(),
    };
    let divided = caret.and_then(|caret| text.split_at_checked(caret.get().checked_sub(start_after)?));
    let (before_caret, behind_caret) = divided.unwrap_or((&text, ""));
    let item = ItemText {
        before_caret: line_ending.apply_to(before_caret),
        behind_caret: line_ending.apply_to(behind_caret),
        replaced_before: origin.text.text_in(range.start..span.start).ok()?.into_owned(),
        replaced_behind: origin.text.text_in(span.end..range.end).ok()?.into_owned(),
    };
    let others = edits.iter().enumerate().filter(|(index, _)| *index < first || last < *index).map(|(_, edit)| with_breaks(edit)).collect();
    Some((Some(item), others))
}

/// Returns `edits` of the text of `origin`, which are not at the word, as edits of the text of `model`, without those that only put in what was put in at the
/// same place since, such as the directive of another item. A directive that comes to where others were put in since is sorted among them (COMPLETION-185).
/// Returns `None` when what one of them replaces is not there any more.
fn moved_edits(edits: Vec<TextEdit>, origin: &ListOrigin, model: &EditorModel) -> Option<Vec<TextEdit>> {
    let snapshot = model.snapshot();
    let at = |offset: ByteOffset, bias: Bias| model.map_offset(offset, origin.text.version(), bias).ok();
    let mut moved = Vec::with_capacity(edits.len());
    for edit in edits {
        let (before, behind) = (at(edit.range.start, Bias::Left)?, at(edit.range.start, Bias::Right)?);
        if edit.range.is_empty() {
            if let Some(directive) = place_among_directives(&snapshot, before..behind, &edit.text) {
                moved.extend(directive.edit);
            } else if edit.text.is_empty() || !snapshot.text_in(before..behind).ok()?.contains(&edit.text) {
                moved.push(TextEdit::insert(before, edit.text));
            }
            continue;
        }
        let end = at(edit.range.end, Bias::Left)?;
        if end < behind || snapshot.text_in(behind..end).ok()? != origin.text.text_in(edit.range).ok()? {
            return None;
        }
        moved.push(TextEdit::new(behind..end, edit.text));
    }
    Some(moved)
}

#[cfg(test)]
#[path = "../tests/unit/committed_edits.rs"]
mod tests;
