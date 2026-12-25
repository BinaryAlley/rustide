//! The [`FakeReferenceSearch`] type.

use std::{
    collections::VecDeque,
    future::poll_fn,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use parking_lot::Mutex;
use rustide_text::{ByteOffset, TextSnapshot};

use crate::{
    LanguageServiceError, PendingReferenceSearchStep, ReferenceSearch, ReferenceSearchStep, fixtures::fake_language_service::FakeLanguageServiceShared,
};

/// The [`ReferenceSearch`] that a [`crate::fixtures::FakeLanguageDocument`] begins: it tells the steps that its service was told to, and records how many were
/// asked for and whether it was dropped before it was over.
#[derive(Debug)]
pub struct FakeReferenceSearch {
    /// The answers and the records, shared with the service of the document.
    shared: Arc<Mutex<FakeLanguageServiceShared>>,
    /// The number of this search among those of its service.
    call: usize,
}

/// A search for references that a [`crate::fixtures::FakeLanguageService`]'s document was asked for, and how far it got.
#[derive(Debug)]
pub(crate) struct FakeReferenceSearchCall {
    /// The number of the document that was asked.
    pub(crate) document: usize,
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The place asked about.
    pub(crate) position: ByteOffset,
    /// The steps to tell next, in order.
    pub(crate) steps: VecDeque<Result<ReferenceSearchStep, LanguageServiceError>>,
    /// How many steps were asked for.
    pub(crate) asked_count: usize,
    /// Wakes the task that waits for the next step.
    pub(crate) waker: Option<Waker>,
    /// Whether the end or a failure was told.
    pub(crate) is_over: bool,
    /// Whether the search was dropped before it was over.
    pub(crate) is_cancelled: bool,
}

impl FakeReferenceSearch {
    /// Creates the search numbered `call`, which tells and records through `shared`.
    pub(crate) const fn new(shared: Arc<Mutex<FakeLanguageServiceShared>>, call: usize) -> Self {
        Self { shared, call }
    }
}

impl Drop for FakeReferenceSearch {
    fn drop(&mut self) {
        if let Some(found) = self.shared.lock().reference_searches.get_mut(self.call) {
            found.is_cancelled = !found.is_over;
        }
    }
}

impl ReferenceSearch for FakeReferenceSearch {
    fn next(&mut self) -> PendingReferenceSearchStep<'_> {
        if let Some(found) = self.shared.lock().reference_searches.get_mut(self.call) {
            found.asked_count = found.asked_count.saturating_add(1);
        }
        Box::pin(poll_fn(|context| {
            self.shared.lock().reference_searches.get_mut(self.call).map_or(Poll::Ready(Err(LanguageServiceError::Outdated)), |found| found.poll_step(context))
        }))
    }
}

impl FakeReferenceSearchCall {
    /// Returns the next step, or leaves `context` to be woken when the test tells one.
    fn poll_step(&mut self, context: &Context<'_>) -> Poll<Result<ReferenceSearchStep, LanguageServiceError>> {
        if self.is_over {
            return Poll::Ready(Err(LanguageServiceError::Outdated));
        }
        let Some(step) = self.steps.pop_front() else {
            self.waker = Some(context.waker().clone());
            return Poll::Pending;
        };
        self.is_over = matches!(step, Ok(ReferenceSearchStep::Finished { .. }) | Err(_));
        Poll::Ready(step)
    }
}
