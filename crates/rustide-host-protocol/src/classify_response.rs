//! The [`ClassifyResponse`] type.

use crate::{RequestId, Utf16Offset};

/// Answers a [`crate::ClassifyRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClassifyResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ClassifyOutcome,
}

/// How a [`crate::ClassifyRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ClassifyOutcome {
    /// The range was classified.
    Classified {
        /// The classified ranges, in order and not overlapping; text no range covers has no classification.
        ranges: Vec<ClassifiedRange>,
    },
    /// The request was cancelled, or the host no longer has the version it asked about.
    Cancelled,
    /// The range could not be classified.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// A classified range of a document's text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClassifiedRange {
    /// Where the range starts.
    pub start: Utf16Offset,
    /// The range's length in UTF-16 code units.
    pub length: u32,
    /// The classification's name, one of the shared classification names (ADR 0003).
    pub classification: String,
}

#[cfg(test)]
#[path = "../tests/unit/classify_response.rs"]
mod tests;
