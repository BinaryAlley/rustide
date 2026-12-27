//! The [`DiagnosticsMap`] type.

use std::{ops::Range, sync::Arc};

use rustide_language::{Diagnostic, DocumentDiagnostics};
use rustide_text::{ByteOffset, TextBuffer, TextEdit, TextVersion};

use crate::classification_map::{growth_of, shifted};

/// The errors, warnings and messages of a document's text, which the editor underlines (DIAG-022).
///
/// They follow edits with the other things known about the text ([`crate::text_followers::TextFollowers`]). Unlike unnecessary code, one whose text is edited
/// stays as long as something of it is left (DIAG-020). An edit costs a few short steps for each. Copies share them.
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
        let length = buffer.snapshot().length();
        found.diagnostics.retain(|diagnostic| diagnostic.range.end <= length);
        found.diagnostics.sort_by(|first, second| first.order().cmp(&second.order()));
        *self = Self { found: Some(Arc::new(found)), answered: version };
    }

    /// Moves the diagnostics along with `edits`, whose ranges refer to the text before them, in order. One is gone when nothing is left of its text, and an
    /// empty one when the text on both of its sides is gone.
    pub(crate) fn apply_edits(&mut self, edits: &[TextEdit]) {
        let Some(found) = self.found.as_deref().filter(|found| !found.diagnostics.is_empty() && !edits.is_empty()) else { return };
        let mut diagnostics = moved(&found.diagnostics, edits);
        diagnostics.sort_by(|first, second| first.order().cmp(&second.order()));
        self.found = Some(Arc::new(DocumentDiagnostics { diagnostics, ..*found }));
    }
}

/// Returns `diagnostics` where `edits` have moved them to, without those of which nothing is left.
fn moved(diagnostics: &[Diagnostic], edits: &[TextEdit]) -> Vec<Diagnostic> {
    let places = EditedPlaces::new(edits);
    let keep = |diagnostic: &Diagnostic| Some(Diagnostic { range: places.moved(&diagnostic.range)?, ..diagnostic.clone() });
    diagnostics.iter().filter_map(keep).collect()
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

    /// Returns where the empty `place` is after the edits, before any text that was put there, or `None` when text on both of its sides was taken away.
    fn moved_empty(&self, place: ByteOffset) -> Option<ByteOffset> {
        let next = self.edits.partition_point(|(edit, _)| edit.range.end < place || (edit.range.end == place && !edit.range.is_empty()));
        let is_gone_before = next.checked_sub(1).and_then(|last| self.edits.get(last)).is_some_and(|(edit, _)| edit.range.end == place);
        match self.edits.get(next) {
            Some((edit, _)) if edit.range.start < place || (is_gone_before && edit.range.start == place && !edit.range.is_empty()) => None,
            Some((_, before)) => Some(shifted(place, *before)),
            None => Some(shifted(place, self.growth)),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics_map.rs"]
mod tests;
