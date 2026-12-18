//! The [`OpenWorkspaceResponse`] type.

use crate::{EvaluationCompletion, RequestId};

/// Ends an [`crate::OpenWorkspaceRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpenWorkspaceResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended: the workspace is loaded, the request was cancelled, or loading failed.
    pub completion: EvaluationCompletion,
}

#[cfg(test)]
#[path = "../tests/unit/open_workspace_response.rs"]
mod tests;
