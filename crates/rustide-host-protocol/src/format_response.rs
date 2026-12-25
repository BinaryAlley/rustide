//! The [`FormatResponse`] type.

use crate::{DocumentChange, RequestId};

/// Answers a [`crate::FormatRequest`] (FORMAT-020).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormatResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: FormatOutcome,
}

/// How a [`crate::FormatRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum FormatOutcome {
    /// The code was formatted.
    Formatted {
        /// The edits, in order and not overlapping, in the offsets of the version the request named. None when nothing has to change.
        edits: Vec<DocumentChange>,
    },
    /// The request was cancelled, or the host does not have the document at the version it asked about.
    Cancelled,
    /// The code could not be formatted.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/format_response.rs"]
mod tests;
