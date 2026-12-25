//! The [`ClassificationToUpdate`] type, and the [`UpdatedClassification`] made of it.

use std::borrow::Cow;

use rustide_syntax::{ClassificationUpdate, ClassifiedSpan};
use rustide_text::{Bias, ByteOffset, TextBuffer, TextVersion};

use crate::{ClassificationMap, VersionedSpan, names_in_edits::follow_by_meaning};

/// The classifications of a document, as they are taken to a background thread for working an update of very much text into them there
/// ([`crate::EditorModel::classification_to_update`]). Taking them is quick, and the document can be edited meanwhile.
#[derive(Debug, Clone)]
pub struct ClassificationToUpdate {
    /// The classifications.
    map: ClassificationMap,
    /// The text they describe, with how it came to be.
    buffer: TextBuffer,
}

impl ClassificationToUpdate {
    /// Takes `map`, which describes the text of `buffer`.
    pub(crate) const fn new(map: ClassificationMap, buffer: TextBuffer) -> Self {
        Self { map, buffer }
    }

    /// Works `update` into the classifications, which was worked out for the text at `version`, and finds the brackets of the text that it is about
    /// (BRACKET-031). This takes time in proportion to that text.
    pub fn update(mut self, update: &ClassificationUpdate, version: TextVersion) -> UpdatedClassification {
        if let Some(moved) = moved_to_current(Cow::Borrowed(update), version, &self.buffer) {
            self.map.apply_moved_update(&moved, version, &self.buffer.snapshot());
        }
        self.map.find_brackets(&self.buffer.snapshot());
        UpdatedClassification { map: self.map, version: self.buffer.version(), classified_version: version }
    }

    /// Finds the brackets of the text where they are not known yet (BRACKET-031). The document that this was taken from has them at once, as far as it was not
    /// edited meanwhile. This takes time in proportion to the text where they are not known.
    pub fn find_brackets(mut self) {
        self.map.find_brackets(&self.buffer.snapshot());
    }
}

/// Classifications that an update was worked into, for [`crate::EditorModel::put_classification`].
#[derive(Debug, Clone)]
pub struct UpdatedClassification {
    /// The classifications.
    pub(crate) map: ClassificationMap,
    /// The version of the text that they describe.
    pub(crate) version: TextVersion,
    /// The version that the update was worked out for.
    pub(crate) classified_version: TextVersion,
}

/// Returns `update`, worked out for the text at `version`, with its offsets moved to the text of `buffer` as it is now (AGENTS.md rule 25); `None` when the
/// version is unknown.
pub(crate) fn moved_to_current<'update>(
    update: Cow<'update, ClassificationUpdate>,
    version: TextVersion,
    buffer: &TextBuffer,
) -> Option<Cow<'update, ClassificationUpdate>> {
    if version == buffer.version() {
        return Some(update);
    }
    let map = |offset: ByteOffset, bias: Bias| buffer.map_offset(offset, version, bias);
    let (Ok(start), Ok(end)) = (map(update.range.start, Bias::Left), map(update.range.end, Bias::Right)) else {
        tracing::debug!(%version, "a classification update for an unknown version was dropped");
        return None;
    };
    let spans = update
        .spans
        .iter()
        .filter_map(|span| {
            let (Ok(span_start), Ok(span_end)) = (map(span.range.start, Bias::Right), map(span.range.end, Bias::Left)) else { return None };
            (span_start < span_end).then_some(ClassifiedSpan { range: span_start..span_end, classification: span.classification })
        })
        .collect();
    Some(Cow::Owned(ClassificationUpdate { range: start..end, spans }))
}

/// Returns `update` of the semantic pass, worked out for the text at `version`, moved to the text of `buffer` as it is now with the names that were edited
/// since, as the classifications that are there already moved with the edits (SYNTAX-004); `None` when the version is unknown.
pub(crate) fn moved_by_meaning(update: ClassificationUpdate, version: TextVersion, buffer: &TextBuffer) -> Option<ClassificationUpdate> {
    if version == buffer.version() {
        return Some(update);
    }
    let map = |offset: ByteOffset, bias: Bias| buffer.map_offset(offset, version, bias);
    let (Ok(start), Ok(end), Ok(edits)) = (map(update.range.start, Bias::Left), map(update.range.end, Bias::Right), buffer.edits_since(version)) else {
        tracing::debug!(%version, "a semantic classification update for an unknown version was dropped");
        return None;
    };
    let spans = update.spans.into_iter().map(|span| VersionedSpan { range: span.range, classification: span.classification, version }).collect();
    let moved = follow_by_meaning(spans, &edits, &mut 0, &buffer.snapshot());
    Some(ClassificationUpdate { range: start..end, spans: moved.into_iter().map(|span| span.classified_at(span.range.clone())).collect() })
}

#[cfg(test)]
#[path = "../tests/unit/classification_to_update.rs"]
mod tests;
