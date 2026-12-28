//! The [`DiagnosticsMap`] type.

use std::{ops::Range, sync::Arc};

use rustide_language::{Diagnostic, DocumentDiagnostics};
use rustide_text::{ByteOffset, TextBuffer, TextEdit, TextSnapshot, TextVersion};

use crate::classification_map::{growth_of, shifted};

/// The errors, warnings and messages of a document's text, which the editor underlines (DIAG-022).
///
/// They follow edits with the other things known about the text ([`crate::text_followers::TextFollowers`]). Unlike unnecessary code, one whose text is edited
/// stays as long as something of it is left (DIAG-020). An edit costs a few short steps for each. Copies share them. What is missing at the end of the file is
/// behind its last text here (DIAG-027), so that everything that shows or tells the places has it there.
#[derive(Debug, Clone, Default)]
pub(crate) struct DiagnosticsMap {
    /// What was found, in the order of [`Diagnostic::order`]; `None` before the first answer.
    found: Option<Arc<DocumentDiagnostics>>,
    /// The version of the text that they were found in.
    answered: TextVersion,
}

impl DiagnosticsMap {
    /// Returns what was found, in the order of [`Diagnostic::order`], or `None` before the first answer.
    pub(crate) fn found(&self) -> Option<&DocumentDiagnostics> {
        self.found.as_deref()
    }

    /// Returns what [`Self::found`] does, to be kept without copying it.
    pub(crate) fn shared(&self) -> Option<Arc<DocumentDiagnostics>> {
        self.found.clone()
    }

    /// Puts `found`, found in the text of `buffer` at `version`, in the place of all others. When the text has changed since, they are moved to the current one
    /// as [`Self::apply_edits`] moves them. Diagnostics that are older than those that are there change nothing (AGENTS.md rule 25).
    pub(crate) fn replace(&mut self, mut found: DocumentDiagnostics, version: TextVersion, buffer: &TextBuffer) {
        if version < self.answered {
            return;
        }
        let Ok(edits) = buffer.edits_since(version) else { return };
        if !edits.is_empty() {
            found.diagnostics = moved(&found.diagnostics, &edits);
        }
        let snapshot = buffer.snapshot();
        found.diagnostics.retain(|diagnostic| diagnostic.range.end <= snapshot.length());
        settle(&mut found.diagnostics, &snapshot);
        *self = Self { found: Some(Arc::new(found)), answered: version };
    }

    /// Moves the diagnostics along with `edits`, whose ranges refer to the text before them, in order, and which made the text `after`. One is gone when
    /// nothing is left of its text, and an empty one when the text on both of its sides is gone.
    pub(crate) fn apply_edits(&mut self, edits: &[TextEdit], after: &TextSnapshot) {
        let Some(found) = self.found.as_deref().filter(|found| !found.diagnostics.is_empty() && !edits.is_empty()) else { return };
        let mut diagnostics = moved(&found.diagnostics, edits);
        settle(&mut diagnostics, after);
        self.found = Some(Arc::new(DocumentDiagnostics { diagnostics, ..*found }));
    }
}

/// Returns `diagnostics` where `edits` have moved them to, without those of which nothing is left.
fn moved(diagnostics: &[Diagnostic], edits: &[TextEdit]) -> Vec<Diagnostic> {
    let places = EditedPlaces::new(edits);
    let keep = |diagnostic: &Diagnostic| Some(Diagnostic { range: places.moved(&diagnostic.range)?, ..diagnostic.clone() });
    diagnostics.iter().filter_map(keep).collect()
}

/// Puts those of `diagnostics` that are empty and at the end of `snapshot`, their text, directly behind its last character that is not white space (DIAG-027),
/// and all into their order.
fn settle(diagnostics: &mut [Diagnostic], snapshot: &TextSnapshot) {
    let end = snapshot.length();
    let mut at_end = diagnostics.iter_mut().filter(|diagnostic| diagnostic.range.start == end).peekable();
    if at_end.peek().is_some()
        && let Some(text_end) = end_of_text(snapshot)
    {
        at_end.for_each(|diagnostic| diagnostic.range = text_end..text_end);
    }
    diagnostics.sort_by(|first, second| first.order().cmp(&second.order()));
}

/// Returns the place behind the last character of `snapshot` that is not white space, or `None` when it has none.
fn end_of_text(snapshot: &TextSnapshot) -> Option<ByteOffset> {
    let mut end = snapshot.length().get();
    for character in snapshot.chars_before(snapshot.length()) {
        if !character.is_whitespace() {
            return Some(ByteOffset::new(end));
        }
        end = end.saturating_sub(character.len_utf8());
    }
    None
}

/// Returns how many bytes of white space end the text that `insertions` put at one place. They come from the last to the first.
fn white_space_at_end<'edits>(insertions: impl Iterator<Item = &'edits TextEdit>) -> usize {
    let mut length = 0_usize;
    for insertion in insertions {
        let text_length = insertion.text.trim_end().len();
        length = length.saturating_add(insertion.text.len().saturating_sub(text_length));
        if text_length > 0 {
            break;
        }
    }
    length
}

/// Where edits move the places of a text. Finding one takes time in proportion to the logarithm of the number of edits.
#[derive(Debug)]
struct EditedPlaces<'edits> {
    /// The edits, each with how many bytes those before it make the text longer.
    edits: Vec<(&'edits TextEdit, isize)>,
    /// How many bytes all of them make it longer.
    growth: isize,
}

impl<'edits> EditedPlaces<'edits> {
    /// Prepares `edits`, whose ranges refer to the text before them, in order.
    fn new(edits: &'edits [TextEdit]) -> Self {
        let mut growth = 0_isize;
        let edits = edits.iter().map(|edit| {
            let before = growth;
            growth = growth.saturating_add(growth_of(edit));
            (edit, before)
        });
        Self { edits: edits.collect(), growth }
    }

    /// Returns where `range` is after the edits, or `None` when it is gone (DIAG-020).
    fn moved(&self, range: &Range<ByteOffset>) -> Option<Range<ByteOffset>> {
        if range.is_empty() {
            return self.moved_empty(range.start).map(|place| place..place);
        }
        let (start, end) = (self.moved_start(range.start), self.moved_end(range.end));
        (start < end).then_some(start..end)
    }

    /// Returns where a place that begins at `start` begins after the edits: behind the text that an edit put there or over it.
    fn moved_start(&self, start: ByteOffset) -> ByteOffset {
        let next = self.edits.partition_point(|(edit, _)| edit.range.end <= start);
        match self.edits.get(next) {
            Some((edit, before)) if edit.range.start <= start => shifted(edit.range.end, before.saturating_add(growth_of(edit))),
            Some((_, before)) => shifted(start, *before),
            None => shifted(start, self.growth),
        }
    }

    /// Returns where a place that ends at `end` ends after the edits: before the text that an edit put there or over it.
    fn moved_end(&self, end: ByteOffset) -> ByteOffset {
        let next = self.edits.partition_point(|(edit, _)| edit.range.end < end);
        match self.edits.get(next) {
            Some((edit, before)) if edit.range.start < end => shifted(edit.range.start, *before),
            Some((_, before)) => shifted(end, *before),
            None => shifted(end, self.growth),
        }
    }

    /// Returns where the empty `place` is after the edits, behind any text that was put there but before the white space at its end, or `None` when text on
    /// both of its sides was taken away.
    fn moved_empty(&self, place: ByteOffset) -> Option<ByteOffset> {
        let next = self.edits.partition_point(|(edit, _)| edit.range.end <= place);
        let ending_there = || self.edits.iter().take(next).rev().map(|(edit, _)| *edit).take_while(|edit| edit.range.end == place);
        let is_gone_before = ending_there().any(|edit| !edit.range.is_empty());
        let growth = match self.edits.get(next) {
            Some((edit, _)) if edit.range.start < place || (is_gone_before && edit.range.start == place) => return None,
            Some((_, before)) => *before,
            None => self.growth,
        };
        let behind = shifted(place, growth).get();
        Some(ByteOffset::new(behind.saturating_sub(white_space_at_end(ending_there().take_while(|edit| edit.range.is_empty())))))
    }
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics_map.rs"]
mod tests;
