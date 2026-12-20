//! The [`BackgroundOutcome`] type.

use std::{mem, sync::Arc};

use parking_lot::Mutex;

/// What work in the background makes, kept where both sides reach it. What a task returns would be dropped on the user interface thread when nobody waits for
/// it any more, and giving back very many results takes far longer than a frame. A clone is the same outcome.
#[derive(Debug)]
pub(crate) struct BackgroundOutcome<T>(Arc<Mutex<OutcomeState<T>>>);

/// Where an outcome is.
#[derive(Debug)]
enum OutcomeState<T> {
    /// The work goes on.
    Awaited,
    /// It is there, and nobody has taken it.
    Ready(T),
    /// It was taken, or nobody wants it.
    Gone,
}

impl<T> Clone for BackgroundOutcome<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> BackgroundOutcome<T> {
    /// Creates the outcome of work that has not ended.
    pub(crate) fn new() -> Self {
        Self(Arc::new(Mutex::new(OutcomeState::Awaited)))
    }

    /// Keeps `outcome` until somebody takes it. When nobody wants it any more it is dropped here, so call it off the user interface thread.
    pub(crate) fn set(&self, outcome: T) {
        let mut state = self.0.lock();
        if matches!(*state, OutcomeState::Awaited) {
            *state = OutcomeState::Ready(outcome);
        } else {
            drop(state);
            drop(outcome);
        }
    }

    /// Takes the outcome if it is there. One that comes later is not kept.
    pub(crate) fn take(&self) -> Option<T> {
        match mem::replace(&mut *self.0.lock(), OutcomeState::Gone) {
            OutcomeState::Ready(outcome) => Some(outcome),
            OutcomeState::Awaited | OutcomeState::Gone => None,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/background_outcome.rs"]
mod tests;
