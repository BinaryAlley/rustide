//! The [`FakeSemanticClassifier`] type.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    task::Waker,
};

use parking_lot::Mutex;
use rustide_text::{ByteOffset, TextChange, TextSnapshot};

use crate::{Classification, ClassificationUpdate, ClassifiedSpan, SemanticClassifier, SemanticDocument, SemanticError, fixtures::FakeSemanticDocument};

/// A [`SemanticClassifier`] that records every document it opened, every version and change each document was given,
/// every classify call and whether each was cancelled, and whether each document was closed.
///
/// Documents and classify calls are numbered from 0 in the order they came, across every document of the classifier.
///
/// By default it answers every classify call at once, giving every occurrence of the words the test chooses, inside the
/// asked range, the classification chosen for it. After [`FakeSemanticClassifier::hold_answers`], a call waits until the
/// test answers it, with [`FakeSemanticClassifier::answer`] or [`FakeSemanticClassifier::answer_with`], or forever. The
/// chosen words should not overlap one another in the texts a test uses.
#[derive(Debug, Default)]
pub struct FakeSemanticClassifier {
    /// What the documents answer with and what they were given, shared with each of them.
    shared: Arc<Mutex<FakeSemanticClassifierShared>>,
}

impl FakeSemanticClassifier {
    /// Makes the answers, from the next one on, give every occurrence of `word` the classification `classification`.
    pub fn classify_word(&self, word: &str, classification: Classification) {
        self.shared.lock().words.push((word.to_owned(), classification));
    }

    /// Makes every later classify call wait until the test answers it.
    pub fn hold_answers(&self) {
        self.shared.lock().should_hold_answers = true;
    }

    /// Returns the path and the text of every document opened, oldest first.
    pub fn opened_documents(&self) -> Vec<(PathBuf, TextSnapshot)> {
        self.shared.lock().documents.iter().map(|document| (document.path.clone(), document.opened.clone())).collect()
    }

    /// Returns every text the document numbered `document` was given after it was opened, with the change each came
    /// with, oldest first; none for a document that was not opened.
    pub fn updates(&self, document: usize) -> Vec<(TextSnapshot, Option<TextChange>)> {
        self.shared.lock().documents.get(document).map_or_else(Vec::new, |found| found.updates.clone())
    }

    /// Returns whether the document numbered `document` was dropped, which closes it.
    pub fn is_closed(&self, document: usize) -> bool {
        self.shared.lock().documents.get(document).is_some_and(|found| found.is_closed)
    }

    /// Returns every classify call, oldest first, as the number of the document it was made on, the text it was made
    /// for and the range it asked for.
    pub fn classify_calls(&self) -> Vec<(usize, TextSnapshot, Range<ByteOffset>)> {
        self.shared.lock().calls.iter().map(|call| (call.document, call.snapshot.clone(), call.range.clone())).collect()
    }

    /// Returns how many classify calls are still waiting for their answer, with their future kept.
    pub fn pending_call_count(&self) -> usize {
        self.shared.lock().calls.iter().filter(|call| !call.is_delivered && !call.is_dropped).count()
    }

    /// Returns whether the future of the classify call numbered `call` was dropped before it gave its answer, which
    /// cancels the call.
    pub fn is_cancelled(&self, call: usize) -> bool {
        self.shared.lock().calls.get(call).is_some_and(|found| found.is_dropped && !found.is_delivered)
    }

    /// Answers the classify call numbered `call` with the chosen words inside its range, as an unheld call is answered.
    pub fn answer(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.calls.get(call) else { return };
            shared.words_in(&found.snapshot, found.range.clone())
        };
        self.answer_with(call, Ok(answer));
    }

    /// Answers the classify call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_with(&self, call: usize, answer: Result<ClassificationUpdate, SemanticError>) {
        let waker = {
            let mut shared = self.shared.lock();
            let Some(found) = shared.calls.get_mut(call) else { return };
            found.answer = Some(answer);
            found.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl SemanticClassifier for FakeSemanticClassifier {
    fn open_document(&self, path: &Path, snapshot: &TextSnapshot) -> Box<dyn SemanticDocument> {
        let mut shared = self.shared.lock();
        let document = shared.documents.len();
        shared.documents.push(FakeOpenedDocument { path: path.to_path_buf(), opened: snapshot.clone(), updates: Vec::new(), is_closed: false });
        Box::new(FakeSemanticDocument::new(Arc::clone(&self.shared), document))
    }
}

/// What a [`FakeSemanticClassifier`] shares with its documents.
#[derive(Debug, Default)]
pub(crate) struct FakeSemanticClassifierShared {
    /// The words to classify, with the classification of each.
    pub(crate) words: Vec<(String, Classification)>,
    /// Whether classify calls wait for the test to answer them.
    pub(crate) should_hold_answers: bool,
    /// Every document opened, oldest first.
    pub(crate) documents: Vec<FakeOpenedDocument>,
    /// Every classify call, oldest first.
    pub(crate) calls: Vec<FakeClassifyCall>,
}

impl FakeSemanticClassifierShared {
    /// Returns the update that gives every occurrence of the chosen words inside `range` of `snapshot` its
    /// classification.
    pub(crate) fn words_in(&self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> ClassificationUpdate {
        let text = snapshot.to_text();
        let mut spans: Vec<ClassifiedSpan> = self
            .words
            .iter()
            .filter(|(word, _)| !word.is_empty())
            .flat_map(|(word, classification)| {
                text.match_indices(word.as_str()).map(|(start, found)| ClassifiedSpan {
                    range: ByteOffset::new(start)..ByteOffset::new(start + found.len()),
                    classification: *classification,
                })
            })
            .filter(|span| span.range.start >= range.start && span.range.end <= range.end)
            .collect();
        spans.sort_by_key(|span| span.range.start);
        ClassificationUpdate { range, spans }
    }
}

/// A document a [`FakeSemanticClassifier`] opened, and what it was given since.
#[derive(Debug)]
pub(crate) struct FakeOpenedDocument {
    /// The path the document was opened with.
    pub(crate) path: PathBuf,
    /// The text the document was opened with.
    pub(crate) opened: TextSnapshot,
    /// Every later text, with the change it came with, oldest first.
    pub(crate) updates: Vec<(TextSnapshot, Option<TextChange>)>,
    /// Whether the document was dropped.
    pub(crate) is_closed: bool,
}

/// A classify call a [`FakeSemanticClassifier`]'s document received, and how far it got.
#[derive(Debug)]
pub(crate) struct FakeClassifyCall {
    /// The number of the document the call was made on.
    pub(crate) document: usize,
    /// The text the call was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The range the call asked for.
    pub(crate) range: Range<ByteOffset>,
    /// The answer, once there is one and until the future gives it.
    pub(crate) answer: Option<Result<ClassificationUpdate, SemanticError>>,
    /// Wakes the task that waits for the answer, once it has polled the future.
    pub(crate) waker: Option<Waker>,
    /// Whether the future gave its answer.
    pub(crate) is_delivered: bool,
    /// Whether the future was dropped.
    pub(crate) is_dropped: bool,
}
