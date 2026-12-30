//! The [`WritingStart`] type.

use std::sync::Arc;

use parking_lot::Mutex;

/// The moment at which files on disk begin to be changed, shared by the threads that change them and the user interface thread, which can forbid it until then.
///
/// Threads that are to write wait for their turn in the background, for as long as other work keeps them from it. What was allowed when they were asked for can
/// be forbidden by the time they get there. Of beginning and forbidding, what comes first counts, so nothing is stopped halfway (RENAME-034, MCPOPTIONS-041).
#[derive(Debug, Clone, Default)]
pub(crate) struct WritingStart(Arc<Mutex<StartState>>);

impl WritingStart {
    /// Begins to write, or goes on with it, and returns whether that is so. It is not once somebody has forbidden it.
    pub(crate) fn try_begin(&self) -> bool {
        let mut state = self.0.lock();
        if matches!(*state, StartState::Waiting) {
            *state = StartState::Begun;
        }
        matches!(*state, StartState::Begun)
    }

    /// Forbids to begin because of `refusal`, which is what the agent is told. This does nothing when the writing has begun or was forbidden before.
    pub(crate) fn forbid(&self, refusal: String) {
        let mut state = self.0.lock();
        if matches!(*state, StartState::Waiting) {
            *state = StartState::Forbidden(refusal);
        }
    }

    /// Returns what the agent is told when the writing was forbidden before it began.
    pub(crate) fn refusal(&self) -> Option<String> {
        match &*self.0.lock() {
            StartState::Forbidden(refusal) => Some(refusal.clone()),
            StartState::Waiting | StartState::Begun => None,
        }
    }
}

/// How far the writing is.
#[derive(Debug, Default)]
enum StartState {
    /// Nothing was changed yet.
    #[default]
    Waiting,
    /// Some thread has begun.
    Begun,
    /// Nobody may begin any more, for the reason given.
    Forbidden(String),
}

#[cfg(test)]
#[path = "../tests/unit/writing_start.rs"]
mod tests;
