//! The [`HighlightSymbolResponse`] type.

use crate::{RequestId, Utf16Offset};

/// Answers a [`crate::HighlightSymbolRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HighlightSymbolResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: HighlightSymbolOutcome,
}

/// How a [`crate::HighlightSymbolRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum HighlightSymbolOutcome {
    /// The places were found.
    Completed {
        /// The places, in order and without overlaps; none where there is no symbol at the position.
        highlights: Vec<HighlightedRange>,
    },
    /// The request was cancelled, or the host no longer has the version it asked about.
    Cancelled,
    /// The places could not be found.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// A place in a document that means the same as the name that was asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HighlightedRange {
    /// Where it begins.
    pub start: Utf16Offset,
    /// Where it ends.
    pub end: Utf16Offset,
    /// What the name does there.
    pub kind: HighlightKind,
}

/// What a name does at a [`HighlightedRange`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HighlightKind {
    /// It is declared there.
    Definition,
    /// It is used there.
    Reference,
}

#[cfg(test)]
#[path = "../tests/unit/highlight_symbol_response.rs"]
mod tests;
