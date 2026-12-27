//! The [`FakeClassifier`] type.

use std::sync::Arc;

use parking_lot::Mutex;
use rustide_text::{TextChange, TextSnapshot};

use crate::{Classification, Classifier, DocumentClassifier, fixtures::FakeDocumentClassifier};

/// A [`Classifier`] whose document classifiers give every occurrence of the words the test chooses the
/// classification chosen for it, and record every text and change they were given.
///
/// Each answer covers the whole text it was given, so it never depends on the change. The chosen words should not
/// overlap one another in the texts a test uses.
#[derive(Debug, Default)]
pub struct FakeClassifier {
    /// What the document classifiers answer with and what they were given, shared with each of them.
    shared: Arc<Mutex<FakeClassifierShared>>,
}

impl FakeClassifier {
    /// Makes the document classifiers, from their next answer on, give every occurrence of `word` the classification
    /// `classification`.
    pub fn classify_word(&self, word: &str, classification: Classification) {
        self.shared.lock().words.push((word.to_owned(), classification));
    }

    /// Returns how many document classifiers were started.
    pub fn started_document_count(&self) -> usize {
        self.shared.lock().started_document_count
    }

    /// Returns how many document classifiers were started and not dropped yet.
    pub fn kept_document_count(&self) -> usize {
        self.shared.lock().kept_document_count
    }

    /// Returns every text the document classifiers were given, with the change each came with, oldest first.
    pub fn calls(&self) -> Vec<(TextSnapshot, Option<TextChange>)> {
        self.shared.lock().calls.clone()
    }
}

impl Classifier for FakeClassifier {
    fn start_document(&self) -> Box<dyn DocumentClassifier> {
        let mut shared = self.shared.lock();
        shared.started_document_count += 1;
        shared.kept_document_count += 1;
        drop(shared);
        Box::new(FakeDocumentClassifier::new(Arc::clone(&self.shared)))
    }
}

/// What a [`FakeClassifier`] shares with its document classifiers.
#[derive(Debug, Default)]
pub(crate) struct FakeClassifierShared {
    /// The words to classify, with the classification of each.
    pub(crate) words: Vec<(String, Classification)>,
    /// How many document classifiers were started.
    pub(crate) started_document_count: usize,
    /// How many of them were not dropped yet.
    pub(crate) kept_document_count: usize,
    /// Every text the document classifiers were given, with the change each came with, oldest first.
    pub(crate) calls: Vec<(TextSnapshot, Option<TextChange>)>,
}
