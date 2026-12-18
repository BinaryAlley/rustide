//! The [`ProjectBuildFinishedNotification`] type.

use crate::{BuildProject, RequestId};

/// Reports how one project of a [`crate::BuildSolutionRequest`] ended. All its output was sent before. A project that is skipped ends without a
/// [`crate::ProjectBuildStartedNotification`]. When the build is cancelled, the projects that had not ended by then are only counted, as skipped, in the
/// [`crate::BuildSolutionResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectBuildFinishedNotification {
    /// The request the project belongs to.
    pub request_id: RequestId,
    /// The project.
    pub project: BuildProject,
    /// How it ended.
    pub outcome: ProjectBuildOutcome,
    /// How long it took, from its start to its end.
    pub duration_milliseconds: u64,
    /// Whether its code was compiled in this build, with or without success. When it was not, what the last compilation reported still holds.
    pub is_compiled: bool,
}

/// How a project's build ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ProjectBuildOutcome {
    /// The project was built.
    Succeeded,
    /// The project could not be built.
    Failed,
    /// There was nothing to do: no part of the build that writes a file had to run.
    UpToDate,
    /// The project was not built.
    Skipped {
        /// Why.
        reason: SkipReason,
    },
}

/// Why a project was not built.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum SkipReason {
    /// A project it needs, directly or through others, failed.
    DependencyFailed {
        /// The absolute path of the project file of the one that failed.
        project_path: String,
    },
    /// The solution configuration does not include it.
    NotInConfiguration,
}

#[cfg(test)]
#[path = "../tests/unit/project_build_finished_notification.rs"]
mod tests;
