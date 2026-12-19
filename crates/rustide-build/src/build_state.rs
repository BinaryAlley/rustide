//! The [`BuildState`] type.

/// What has become of a build (BUILD-070).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuildState {
    /// It runs, or saves the changed files first.
    Running,
    /// It was cancelled, and what it runs has not ended yet.
    Cancelling,
    /// It ended, and nothing failed.
    Succeeded,
    /// It ended, and a project failed or the build as a whole.
    Failed,
    /// It ended because it was cancelled.
    Cancelled,
    /// It could not begin, because a file could not be saved (BUILD-021).
    NotStarted,
}

impl BuildState {
    /// Returns whether the build has not ended yet.
    pub(crate) const fn is_running(self) -> bool {
        matches!(self, Self::Running | Self::Cancelling)
    }

    /// Returns what automation calls the state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Cancelling => "cancelling",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::NotStarted => "notStarted",
        }
    }
}
