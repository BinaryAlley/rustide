//! The [`ProjectBuildStartedNotification`] type.

use crate::{ProjectNumber, RequestId};

/// Reports that the host starts to build one project of a [`crate::BuildSolutionRequest`]. A project that is skipped never starts.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectBuildStartedNotification {
    /// The request the project belongs to.
    pub request_id: RequestId,
    /// The project.
    pub project: BuildProject,
}

/// A project as one build sees it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildProject {
    /// The project's number in this build.
    pub number: ProjectNumber,
    /// The absolute path of the project file.
    pub path: String,
    /// The project's own configuration, which the solution maps its configuration to, or `None` when the solution names none for it.
    pub configuration: Option<String>,
    /// The project's own platform, such as `AnyCPU`, or `None` when the solution names none for it.
    pub platform: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/project_build_started_notification.rs"]
mod tests;
