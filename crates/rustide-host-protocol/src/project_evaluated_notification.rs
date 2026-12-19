//! The [`ProjectEvaluatedNotification`] type.

use crate::{EvaluatedProject, RequestId};

/// Reports that the host finished evaluating one project of an [`crate::EvaluateProjectsRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectEvaluatedNotification {
    /// The request the project belongs to.
    pub request_id: RequestId,
    /// The absolute path of the project file, as the request gave it.
    pub project_path: String,
    /// What the evaluation produced.
    pub outcome: ProjectEvaluationOutcome,
}

/// What evaluating one project produced.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ProjectEvaluationOutcome {
    /// The project was evaluated.
    Evaluated {
        /// What the evaluation found.
        project: Box<EvaluatedProject>,
    },
    /// The project could not be evaluated.
    Failed {
        /// MSBuild's message, passed through unchanged.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/project_evaluated_notification.rs"]
mod tests;
