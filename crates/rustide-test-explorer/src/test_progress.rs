//! The [`TestProgress`] type.

/// How far a test is in the run that goes on, while it has no result of that run (TESTEXP-033). A group takes it from its tests: it runs while one of them
/// does, and waits while one of them waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TestProgress {
    /// It is part of the run and has not begun.
    Waiting,
    /// It runs.
    Running,
}

impl TestProgress {
    /// Returns the name of the progress in the states that agents read.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Running => "running",
        }
    }

    /// Returns the icon that stands in place of the state's while the run goes on.
    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::Waiting => "test-waiting",
            Self::Running => "test-running",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_progress.rs"]
mod tests;
