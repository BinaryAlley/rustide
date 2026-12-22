//! The [`TestState`] type.

/// What is known of a test from its last run (TESTEXP-024). The order is the one in which a group takes the state of its tests: the first that occurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TestState {
    /// It ran and failed.
    Failed,
    /// The test framework left it out.
    Skipped,
    /// It ran and passed.
    Passed,
    /// It has no result.
    NotRun,
}

impl TestState {
    /// All states, in the order in which a group takes the state of its tests.
    pub const ALL: [Self; 4] = [Self::Failed, Self::Skipped, Self::Passed, Self::NotRun];

    /// Returns the name of the state in the states that agents read.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::Passed => "passed",
            Self::NotRun => "notRun",
        }
    }

    /// Returns the name of the state as the window writes it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Failed => "Failed",
            Self::Skipped => "Skipped",
            Self::Passed => "Passed",
            Self::NotRun => "Not Run",
        }
    }

    /// Returns the icon of the state. A result that `is_outdated` has the outline of it; a test that is not run has an outline anyway (TESTEXP-024).
    pub(crate) const fn icon(self, is_outdated: bool) -> &'static str {
        match (self, is_outdated) {
            (Self::Failed, false) => "test-failed",
            (Self::Failed, true) => "test-failed-outdated",
            (Self::Skipped, false) => "test-skipped",
            (Self::Skipped, true) => "test-skipped-outdated",
            (Self::Passed, false) => "test-passed",
            (Self::Passed, true) => "test-passed-outdated",
            (Self::NotRun, _) => "test-not-run",
        }
    }

    /// Returns the place of the state in [`Self::ALL`], which is its place wherever numbers are kept for each state.
    pub(crate) const fn place(self) -> usize {
        match self {
            Self::Failed => 0,
            Self::Skipped => 1,
            Self::Passed => 2,
            Self::NotRun => 3,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_state.rs"]
mod tests;
