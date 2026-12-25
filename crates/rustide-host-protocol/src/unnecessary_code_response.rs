//! The [`UnnecessaryCodeResponse`] type.

use crate::{RequestId, Utf16Offset};

/// Answers an [`crate::UnnecessaryCodeRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnnecessaryCodeResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: UnnecessaryCodeOutcome,
}

/// How an [`crate::UnnecessaryCodeRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum UnnecessaryCodeOutcome {
    /// The document was analyzed.
    Completed {
        /// The unnecessary pieces, in the order of the text; of two that begin at the same place the longer one is first. One may lie inside another, but no
        /// two overlap only in part, and none is empty.
        ranges: Vec<UnnecessaryRange>,
    },
    /// The request was cancelled, or the host does not have the document at the version it asked about.
    Cancelled,
    /// The document could not be analyzed.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// A piece of a document's text that does nothing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnnecessaryRange {
    /// Where the piece starts.
    pub start: Utf16Offset,
    /// The piece's length in UTF-16 code units.
    pub length: u32,
    /// What the piece is.
    pub kind: UnnecessaryCodeKind,
}

/// What an [`UnnecessaryRange`] is (SYNTAX-086).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnnecessaryCodeKind {
    /// A `using` directive that nothing in the file needs.
    UnusedUsing,
    /// A cast without which the program does the same.
    RedundantCast,
    /// A `this` without which the name behind it means the same.
    UnneededThis,
    /// A statement that can never run.
    UnreachableStatement,
}

#[cfg(test)]
#[path = "../tests/unit/unnecessary_code_response.rs"]
mod tests;
