//! The [`RunningSearch`] type.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui::Task;
use rustide_text_search::TextQuery;

/// The search that runs in a document. There is one at most (QUICKFIND-016): each copies the whole text, and one that is stopped ends only at its next match.
/// Dropping it stops it.
#[derive(Debug)]
pub(crate) struct RunningSearch {
    /// What it looks for.
    pub(crate) query: TextQuery,
    /// Stops it when set.
    is_stopped: Arc<AtomicBool>,
    /// Takes over what it finds, also when it was stopped.
    _following: Task<()>,
}

impl RunningSearch {
    /// Creates the search for `query` whose end `following` waits for, and that ends early once `is_stopped` is set.
    pub(crate) const fn new(query: TextQuery, is_stopped: Arc<AtomicBool>, following: Task<()>) -> Self {
        Self { query, is_stopped, _following: following }
    }

    /// Makes the search end as soon as it can.
    pub(crate) fn stop(&self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

impl Drop for RunningSearch {
    fn drop(&mut self) {
        self.stop();
    }
}
