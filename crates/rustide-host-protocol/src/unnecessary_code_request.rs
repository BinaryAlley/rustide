//! The [`UnnecessaryCodeRequest`] type.

use crate::RequestId;

/// Asks the host for the code of an open document that does nothing, so that it can be faded (SYNTAX-092).
///
/// The whole document has to be analyzed for it, so the host lets every other request go first (SYNTAX-087). It answers with one
/// [`crate::UnnecessaryCodeResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnnecessaryCodeRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text to analyze.
    pub version: u64,
}

#[cfg(test)]
#[path = "../tests/unit/unnecessary_code_request.rs"]
mod tests;
