//! The [`CountReferencesRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host how often what is declared at a position of an open document is used (REFHINT-030).
///
/// The host answers with one [`crate::CountReferencesResponse`], which can take long; it answers other requests meanwhile.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountReferencesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// Where the declared name begins.
    pub position: Utf16Offset,
    /// The largest number of interest: the host stops counting once it knows that there are more places. 0 only asks whether there is any.
    pub limit: u32,
}

#[cfg(test)]
#[path = "../tests/unit/count_references_request.rs"]
mod tests;
