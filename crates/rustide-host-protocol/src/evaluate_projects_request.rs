//! The [`EvaluateProjectsRequest`] type.

use crate::RequestId;

/// Asks the host to evaluate projects with MSBuild, and to report each one as it finishes.
///
/// The host answers with one [`crate::ProjectEvaluatedNotification`] per project, in the order evaluations finish,
/// then one [`crate::EvaluateProjectsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvaluateProjectsRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder of the solution. MSBuild is located from here, so that a `global.json` above it chooses the SDK.
    pub solution_folder: String,
    /// The absolute paths of the project files to evaluate.
    pub project_paths: Vec<String>,
    /// The solution configuration to evaluate in, such as `Debug`, or `None` for the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<String>,
    /// The solution platform to evaluate in, such as `Any CPU`, or `None` for the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/evaluate_projects_request.rs"]
mod tests;
