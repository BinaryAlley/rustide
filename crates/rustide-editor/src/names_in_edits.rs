//! How the spans of the semantic pass follow edits: a name that is edited keeps its color as a whole, until the next answer comes (SYNTAX-004).

use rustide_text::{ByteOffset, TextEdit, TextSnapshot};

use crate::{
    VersionedSpan,
    classification_family::ClassificationFamily,
    classification_map::{growth_of, moved_spans, shifted},
    completion_session::is_name_character,
};

/// Returns what is left of `spans`, in order, after `edits`, which made the text `after` and whose ranges refer to the text the spans were in. `growth` is how
/// many bytes the text grew before the first edit, and after it how many it grew in all.
///
/// Spans move as [`moved_spans`] says, except that a name also takes in what is put at its start or its end and belongs to it, and is split by what cannot be
/// part of a name. A keyword that is not that word any more, and a sign that an edit reached into, are gone.
pub(crate) fn follow_by_meaning(mut spans: Vec<VersionedSpan>, edits: &[TextEdit], growth: &mut isize, after: &TextSnapshot) -> Vec<VersionedSpan> {
    let new_texts = new_texts(edits, *growth);
    let mut remaining = edits;
    spans.retain(|span| {
        while let Some((_, rest)) = remaining.split_first().filter(|(edit, _)| edit.range.end <= span.range.start) {
            remaining = rest;
        }
        let is_cut = remaining.first().is_some_and(|edit| edit.range.start < span.range.end);
        !(is_cut && matches!(ClassificationFamily::of(span.classification), ClassificationFamily::Keyword | ClassificationFamily::Sign))
    });
    let mut nearby = new_texts.as_slice();
    let mut whole = Vec::with_capacity(spans.len());
    for span in moved_spans(spans, edits, growth) {
        while let Some((_, rest)) = nearby.split_first().filter(|(new_text, _)| new_text.end < span.range.start) {
            nearby = rest;
        }
        let mut touching = nearby.iter().take_while(|new_text| new_text.start <= span.range.end);
        match ClassificationFamily::of(span.classification) {
            ClassificationFamily::Name => add_name(&mut whole, &span, touching),
            ClassificationFamily::Keyword if touching.next().is_some() && !is_whole_word(&span, after) => {}
            ClassificationFamily::Keyword
            | ClassificationFamily::Sign
            | ClassificationFamily::Link
            | ClassificationFamily::Comment
            | ClassificationFamily::String
            | ClassificationFamily::Number
            | ClassificationFamily::Preprocessor
            | ClassificationFamily::Inactive => whole.push(span),
        }
    }
    whole
}

/// Text that edits put in one place.
#[derive(Debug, Clone, Copy)]
struct NewText {
    /// Where it starts in the text after the edits.
    start: ByteOffset,
    /// Where it ends.
    end: ByteOffset,
    /// Where the characters end that it starts with and that can be part of a name.
    name_end: ByteOffset,
    /// Where the characters start that it ends with and that can be part of a name.
    name_start: ByteOffset,
}

/// Returns the text that each of `edits` puts in, in order, the text having grown by `growth` before the first. What several put in at one place is one.
fn new_texts(edits: &[TextEdit], growth: isize) -> Vec<NewText> {
    let mut moved_before = growth;
    let mut new_texts: Vec<NewText> = Vec::with_capacity(edits.len());
    for edit in edits {
        let start = shifted(edit.range.start, moved_before);
        moved_before = moved_before.saturating_add(growth_of(edit));
        let at = |bytes: usize| ByteOffset::new(start.get().saturating_add(bytes));
        let end = at(edit.text.len());
        let name_end = at(edit.text.find(|character| !is_name_character(character)).unwrap_or(edit.text.len()));
        let name_start = at(edit.text.trim_end_matches(is_name_character).len());
        match new_texts.last_mut().filter(|last| last.end == start) {
            Some(last) => {
                last.name_end = if last.name_end == start { name_end } else { last.name_end };
                last.name_start = if name_start == start { last.name_start } else { name_start };
                last.end = end;
            }
            None => new_texts.push(NewText { start, end, name_end, name_start }),
        }
    }
    new_texts
}

/// Adds to `whole` what is left of the name `span`, with what belongs to it of the new text `touching` it. Parts that new text joins to one name are one span.
fn add_name<'text>(whole: &mut Vec<VersionedSpan>, span: &VersionedSpan, touching: impl Iterator<Item = &'text NewText>) {
    let mut add = |old_start: ByteOffset, joined: Option<&NewText>, old_end: ByteOffset, end: ByteOffset| {
        if old_start >= old_end {
            return;
        }
        let taken_until = whole.last().map_or_else(ByteOffset::default, |last| last.range.end);
        let start = joined.map_or(old_start, |new_text| new_text.name_start).max(taken_until);
        let is_same = |last: &&mut VersionedSpan| last.range.end == start && last.classification == span.classification && last.version == span.version;
        match whole.last_mut().filter(|_| joined.is_some()).filter(is_same) {
            Some(last) => last.range.end = end,
            None => whole.push(span.at(start..end)),
        }
    };
    let (mut old_start, mut joined) = (span.range.start, None);
    for new_text in touching {
        add(old_start, joined, new_text.start, new_text.name_end);
        old_start = old_start.max(new_text.end);
        joined = Some(new_text);
    }
    add(old_start, joined, span.range.end, span.range.end);
}

/// Returns whether nothing that can be part of a name stands right beside `span` in `text`.
fn is_whole_word(span: &VersionedSpan, text: &TextSnapshot) -> bool {
    !text.character_before(span.range.start).is_some_and(is_name_character) && !text.character_after(span.range.end).is_some_and(is_name_character)
}

#[cfg(test)]
#[path = "../tests/unit/names_in_edits.rs"]
mod tests;
