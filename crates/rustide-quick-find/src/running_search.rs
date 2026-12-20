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
    /// The number of the area that it looks in, or [`crate::document_area::WHOLE_DOCUMENT`].
    pub(crate) area: u64,
    /// Whether it works out a replacement. One that was started is always carried out (QUICKFIND-024).
    pub(crate) is_replacement: bool,
    /// Stops it when set.
    is_stopped: Arc<AtomicBool>,
    /// Takes over what it finds, also when it was stopped.
    _following: Task<()>,
}

impl RunningSearch {
    /// Creates the search for `query` in the area with the number `area`, whose end `following` waits for, and that ends early once `is_stopped` is set.
    pub(crate) fn new((query, area): (TextQuery, u64), is_stopped: Arc<AtomicBool>, following: Task<()>) -> Self {
        Self { query, area, is_replacement: false, is_stopped, _following: following }
    }

    /// Creates the work on a replacement of the matches of `query` in the area with the number `area`, whose end `following` waits for, and that ends early
    /// once `is_stopped` is set.
    pub(crate) fn for_replacement((query, area): (TextQuery, u64), is_stopped: Arc<AtomicBool>, following: Task<()>) -> Self {
        Self { query, area, is_replacement: true, is_stopped, _following: following }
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
