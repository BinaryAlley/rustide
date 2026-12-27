//! The [`FakeDocumentClassifier`] type.

use std::sync::Arc;

use parking_lot::Mutex;
use rustide_text::{ByteOffset, TextChange, TextSnapshot};

use crate::{ClassificationUpdate, ClassifiedSpan, DocumentClassifier, fixtures::fake_classifier::FakeClassifierShared};

/// The [`DocumentClassifier`] a [`crate::fixtures::FakeClassifier`] starts: it classifies the words its classifier was
/// told to, over the whole text, and records what it was given.
#[derive(Debug)]
pub struct FakeDocumentClassifier {
    /// The words to classify and the record of calls, shared with the classifier that started it.
    shared: Arc<Mutex<FakeClassifierShared>>,
}

impl FakeDocumentClassifier {
    /// Creates a document classifier that answers and records through `shared`.
    pub(crate) const fn new(shared: Arc<Mutex<FakeClassifierShared>>) -> Self {
        Self { shared }
    }
}

impl DocumentClassifier for FakeDocumentClassifier {
    fn classify(&mut self, snapshot: &TextSnapshot, change: Option<TextChange>) -> ClassificationUpdate {
        let mut shared = self.shared.lock();
        shared.calls.push((snapshot.clone(), change));
        let text = snapshot.to_text();
        let mut spans: Vec<ClassifiedSpan> = shared
            .words
            .iter()
            .filter(|(word, _)| !word.is_empty())
            .flat_map(|(word, classification)| {
                text.match_indices(word.as_str()).map(|(start, found)| ClassifiedSpan {
                    range: ByteOffset::new(start)..ByteOffset::new(start + found.len()),
                    classification: *classification,
                })
            })
            .collect();
        spans.sort_by_key(|span| span.range.start);
        ClassificationUpdate { range: ByteOffset::new(0)..snapshot.length(), spans }
    }
}

impl Drop for FakeDocumentClassifier {
    fn drop(&mut self) {
        let mut shared = self.shared.lock();
        shared.kept_document_count = shared.kept_document_count.saturating_sub(1);
    }
}
