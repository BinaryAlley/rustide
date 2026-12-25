//! The [`FindReferencesResponse`] type.

use crate::RequestId;

/// Answers a [`crate::FindReferencesRequest`], after the last [`crate::ReferencesFoundNotification`] of it (FINDREF-027).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindReferencesResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: FindReferencesOutcome,
}

/// How a [`crate::FindReferencesRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum FindReferencesOutcome {
    /// The search came to its end, and everything it found was told.
    Completed {
        /// The short name of the symbol at the position, empty when there is none.
        symbol: String,
        /// Whether there are more places than the host tells.
        has_more: bool,
    },
    /// The request was cancelled, or the host does not have the document at the version it asked about.
    Cancelled,
    /// The search failed; what was told before stays true.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/find_references_response.rs"]
mod tests;
