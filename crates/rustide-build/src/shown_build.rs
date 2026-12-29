//! The [`ShownBuild`] type.

use std::time::Duration;

use rustide_host_protocol::BuildTask;

use crate::{build_state::BuildState, ended_build::ProjectCounts};

/// What the status bar shows of a build at one moment (BUILD-053, BUILD-054).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownBuild {
    /// What it does.
    pub(crate) task: BuildTask,
    /// What has become of it.
    pub(crate) state: BuildState,
    /// How long it took, or runs already.
    pub(crate) duration: Duration,
    /// How many projects it covers; 0 until the host has said it.
    pub(crate) project_count: u32,
    /// The projects that have ended.
    pub(crate) projects: ProjectCounts,
    /// The name of the project that started last.
    pub(crate) last_started_project: Option<String>,
    /// The number of errors.
    pub(crate) error_count: u32,
    /// The number of warnings.
    pub(crate) warning_count: u32,
}
