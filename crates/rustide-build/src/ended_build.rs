//! The [`EndedBuild`] and [`ProjectCounts`] types.

use std::time::Duration;

use crate::build_state::BuildState;

/// What a build came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EndedBuild {
    /// How it ended.
    pub(crate) state: BuildState,
    /// How long it took.
    pub(crate) duration: Duration,
    /// The numbers of projects.
    pub(crate) projects: ProjectCounts,
    /// The number of errors.
    pub(crate) error_count: u32,
    /// The number of warnings.
    pub(crate) warning_count: u32,
}

/// The numbers of a build's projects that have ended, by their result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ProjectCounts {
    /// Those that were built.
    pub(crate) succeeded: u32,
    /// Those that could not be built.
    pub(crate) failed: u32,
    /// Those that needed no building.
    pub(crate) up_to_date: u32,
    /// Those that were not built.
    pub(crate) skipped: u32,
}

impl ProjectCounts {
    /// Returns how many projects have ended, however they did.
    pub(crate) const fn ended(self) -> u32 {
        self.succeeded.saturating_add(self.failed).saturating_add(self.up_to_date).saturating_add(self.skipped)
    }

    /// Returns how many of `project_count` projects are in none of the numbers.
    pub(crate) const fn missing_from(self, project_count: u32) -> u32 {
        project_count.saturating_sub(self.succeeded).saturating_sub(self.failed).saturating_sub(self.up_to_date).saturating_sub(self.skipped)
    }
}
