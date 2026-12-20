//! The [`CountReferencesResponse`] type.

use crate::RequestId;

/// Answers a [`crate::CountReferencesRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountReferencesResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: CountReferencesOutcome,
}

/// How a [`crate::CountReferencesRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum CountReferencesOutcome {
    /// The places were counted.
    Completed {
        /// The number of places, at most the limit that was asked for; `None` where nothing is declared at the position.
        count: Option<u32>,
        /// Whether there are more places than the limit.
        has_more: bool,
    },
    /// The request was cancelled, or the host no longer has the version it asked about.
    Cancelled,
    /// The places could not be counted.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/count_references_response.rs"]
mod tests;
