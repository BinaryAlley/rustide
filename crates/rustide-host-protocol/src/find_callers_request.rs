//! The [`FindCallersRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host which methods use the member declared at a position of an open document in their own body and can be tests (REFHINT-033).
///
/// The host answers with one [`crate::FindCallersResponse`], which can take long; it answers other requests meanwhile.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindCallersRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// Where the declared name begins.
    pub position: Utf16Offset,
    /// The absolute paths of the project files whose methods are of interest.
    pub project_paths: Vec<String>,
}

#[cfg(test)]
#[path = "../tests/unit/find_callers_request.rs"]
mod tests;
