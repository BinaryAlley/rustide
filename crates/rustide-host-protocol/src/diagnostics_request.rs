//! The [`DiagnosticsRequest`] type.

use crate::RequestId;

/// Asks the host for the errors, warnings and messages of an open document (DIAG-040).
///
/// The whole document has to be analyzed for it, so the host lets every request that somebody waits for go first (DIAG-014). It answers with one
/// [`crate::DiagnosticsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticsRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text to analyze.
    pub version: u64,
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics_request.rs"]
mod tests;
