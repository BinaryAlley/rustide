//! The [`CSharpLanguageService`] type.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{ClassifyOutcome, ClassifyRequest, DocumentChange, MessageFromHost, MessageToHost, Utf16Offset};
use rustide_language::{LanguageDocument, LanguageService, LanguageServiceError, SemanticClassification};
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, TextChange, TextSnapshot};
use rustide_workspace::LanguageHostClient;

/// The semantic pass of C# coloring (specs/editor/syntax-coloring.md): the language host classifies the text with
/// Roslyn, which knows what each name refers to.
///
/// Each open document is mirrored to the host through `host`, versions and all; classification answers come back in
/// the host's UTF-16 offsets and are turned into byte offsets of the version asked about.
#[derive(Debug, Clone)]
pub struct CSharpLanguageService {
    /// The language host.
    host: LanguageHostClient,
}

impl CSharpLanguageService {
    /// Creates the semantic pass, sending its requests to `host`.
    pub const fn new(host: LanguageHostClient) -> Self {
        Self { host }
    }
}

impl LanguageService for CSharpLanguageService {
    fn open_document(&self, path: &Path, snapshot: &TextSnapshot) -> Box<dyn LanguageDocument> {
        self.host.open_document(path, snapshot);
        Box::new(CSharpLanguageDocument { host: self.host.clone(), path: path.to_owned(), previous: snapshot.clone() })
    }
}

/// One C# document mirrored to the language host.
#[derive(Debug)]
struct CSharpLanguageDocument {
    /// The language host.
    host: LanguageHostClient,
    /// The document's file.
    path: PathBuf,
    /// The version of the text the host was last given.
    previous: TextSnapshot,
}

impl LanguageDocument for CSharpLanguageDocument {
    fn update(&mut self, snapshot: &TextSnapshot, change: Option<TextChange>) {
        match change.and_then(|change| self.document_change(snapshot, change)) {
            Some(document_change) => self.host.change_document(&self.path, snapshot, vec![document_change]),
            None => self.host.open_document(&self.path, snapshot),
        }
        self.previous = snapshot.clone();
    }

    fn classify(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> SemanticClassification {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let start = utf16_offset(snapshot, range.start);
        let end = utf16_offset(snapshot, range.end);
        let pending = self.host.request(|request_id| MessageToHost::ClassifyRequest(ClassifyRequest { request_id, path, version, start, end }));
        let snapshot = snapshot.clone();
        Box::pin(async move {
            match pending.await {
                Ok(MessageFromHost::ClassifyResponse(response)) => match response.outcome {
                    ClassifyOutcome::Classified { ranges } => Ok(update_of(&snapshot, range, &ranges)),
                    ClassifyOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                    ClassifyOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
                },
                Ok(other) => Err(LanguageServiceError::Unavailable { reason: format!("the host answered with {other:?}") }),
                Err(error) => Err(LanguageServiceError::Unavailable { reason: error.to_string() }),
            }
        })
    }
}

impl CSharpLanguageDocument {
    /// Returns `change`, which made `snapshot` from the previous text, in the host's UTF-16 terms; `None` when it does not
    /// fit the texts.
    fn document_change(&self, snapshot: &TextSnapshot, change: TextChange) -> Option<DocumentChange> {
        let text = snapshot.text_in(change.start..change.new_end).ok()?.into_owned();
        (change.old_end <= self.previous.length()).then(|| DocumentChange {
            start: utf16_offset(&self.previous, change.start),
            end: utf16_offset(&self.previous, change.old_end),
            text,
        })
    }
}

impl Drop for CSharpLanguageDocument {
    fn drop(&mut self) {
        self.host.close_document(&self.path);
    }
}

/// Returns `offset` of `snapshot` in UTF-16 code units, as the host counts.
fn utf16_offset(snapshot: &TextSnapshot, offset: ByteOffset) -> Utf16Offset {
    Utf16Offset::new(u32::try_from(snapshot.utf16_of(offset)).unwrap_or(u32::MAX))
}

/// Returns the update the host's `ranges` make for `range` of `snapshot`: the ranges in byte offsets, cut to `range`,
/// without those whose classification is not a known one.
fn update_of(snapshot: &TextSnapshot, range: Range<ByteOffset>, ranges: &[rustide_host_protocol::ClassifiedRange]) -> ClassificationUpdate {
    let spans = ranges
        .iter()
        .filter_map(|found| {
            let classification = Classification::WELL_KNOWN.iter().copied().find(|known| known.name() == found.classification)?;
            let start_units = usize::try_from(found.start.get()).ok()?;
            let end_units = start_units.saturating_add(usize::try_from(found.length).ok()?);
            let start = snapshot.offset_of_utf16(start_units).max(range.start);
            let end = snapshot.offset_of_utf16(end_units).min(range.end);
            (start < end).then_some(ClassifiedSpan { range: start..end, classification })
        })
        .collect();
    ClassificationUpdate { range, spans }
}

#[cfg(test)]
#[path = "../tests/unit/csharp_language_service.rs"]
mod tests;
