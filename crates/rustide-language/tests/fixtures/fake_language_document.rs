//! The [`FakeLanguageDocument`] type.

use std::{
    future::Future,
    ops::Range,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use parking_lot::Mutex;
use rustide_syntax::ClassificationUpdate;
use rustide_text::{ByteOffset, TextChange, TextSnapshot};

use crate::{
    LanguageDocument, LanguageServiceError, SemanticClassification,
    fixtures::fake_language_service::{FakeClassifyCall, FakeLanguageServiceShared},
};

/// The [`LanguageDocument`] a [`crate::fixtures::FakeLanguageService`] opens: it records what it is given, answers
/// as its classifier was told to, and marks itself closed when dropped.
#[derive(Debug)]
pub struct FakeLanguageDocument {
    /// The answers and the records, shared with the classifier that opened it.
    shared: Arc<Mutex<FakeLanguageServiceShared>>,
    /// The number of this document among those its classifier opened.
    document: usize,
}

impl FakeLanguageDocument {
    /// Creates the document numbered `document`, which answers and records through `shared`.
    pub(crate) const fn new(shared: Arc<Mutex<FakeLanguageServiceShared>>, document: usize) -> Self {
        Self { shared, document }
    }
}

impl Drop for FakeLanguageDocument {
    fn drop(&mut self) {
        if let Some(found) = self.shared.lock().documents.get_mut(self.document) {
            found.is_closed = true;
        }
    }
}

impl LanguageDocument for FakeLanguageDocument {
    fn update(&mut self, snapshot: &TextSnapshot, change: Option<TextChange>) {
        if let Some(found) = self.shared.lock().documents.get_mut(self.document) {
            found.updates.push((snapshot.clone(), change));
        }
    }

    fn classify(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> SemanticClassification {
        let mut shared = self.shared.lock();
        let answer = (!shared.should_hold_answers).then(|| Ok(shared.words_in(snapshot, range.clone())));
        let call = shared.calls.len();
        shared.calls.push(FakeClassifyCall {
            document: self.document,
            snapshot: snapshot.clone(),
            range,
            answer,
            waker: None,
            is_delivered: false,
            is_dropped: false,
        });
        Box::pin(FakeSemanticAnswer { shared: Arc::clone(&self.shared), call })
    }
}

/// The future of one classify call of a [`FakeLanguageDocument`]: ready once the call has an answer, and recording
/// whether it gave it or was dropped.
struct FakeSemanticAnswer {
    /// The records, where the call's answer arrives.
    shared: Arc<Mutex<FakeLanguageServiceShared>>,
    /// The number of the call.
    call: usize,
}

impl Drop for FakeSemanticAnswer {
    fn drop(&mut self) {
        if let Some(found) = self.shared.lock().calls.get_mut(self.call) {
            found.is_dropped = true;
        }
    }
}

impl Future for FakeSemanticAnswer {
    type Output = Result<ClassificationUpdate, LanguageServiceError>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut shared = self.shared.lock();
        let Some(found) = shared.calls.get_mut(self.call) else {
            return Poll::Ready(Err(LanguageServiceError::Outdated));
        };
        if let Some(answer) = found.answer.take() {
            found.is_delivered = true;
            return Poll::Ready(answer);
        }
        found.waker = Some(context.waker().clone());
        Poll::Pending
    }
}
