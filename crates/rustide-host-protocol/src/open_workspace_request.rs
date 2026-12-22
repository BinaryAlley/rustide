//! The [`OpenWorkspaceRequest`] type.

use crate::RequestId;

/// Asks the host to load a solution's projects for the language services, which every request about documents needs.
///
/// The host answers with one [`crate::OpenWorkspaceResponse`]. Until it has, requests about documents may fail.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpenWorkspaceRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the solution file.
    pub solution_path: String,
    /// The solution configuration whose symbols the language services use, or `None` for the solution's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<String>,
    /// The solution platform whose symbols the language services use, or `None` for the solution's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/open_workspace_request.rs"]
mod tests;
