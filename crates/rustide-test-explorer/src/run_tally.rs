//! The [`RunTally`] type.

/// How far the run is that the tests were last told of: what the rows of the list show of it. Whoever started the run reads it there, so that it never says
/// more than the rows do (TESTEXP-110).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RunTally {
    /// The number of the run, or 0 before the first one.
    pub(crate) number: u64,
    /// Whether the run has ended.
    pub(crate) is_ended: bool,
    /// How many tests the run covers, once it began to run them.
    pub(crate) test_count: usize,
    /// How many of them passed.
    pub(crate) passed_count: usize,
    /// How many of them failed, also those that the run left unfinished when it was broken off.
    pub(crate) failed_count: usize,
    /// How many of them were skipped.
    pub(crate) skipped_count: usize,
}

impl RunTally {
    /// Returns how many tests of the run have a result of it.
    pub(crate) const fn finished_count(&self) -> usize {
        self.passed_count.saturating_add(self.failed_count).saturating_add(self.skipped_count)
    }
}

#[cfg(test)]
#[path = "../tests/unit/run_tally.rs"]
mod tests;
