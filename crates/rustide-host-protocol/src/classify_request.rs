//! The [`ClassifyRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host what each piece of a range of an open document is, for coloring (the semantic pass of
/// specs/editor/syntax-coloring.md).
///
/// The host answers with one [`crate::ClassifyResponse`] for this version, or a cancelled or failed one when it no
/// longer has that version.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClassifyRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the range refers to.
    pub version: u64,
    /// Where the range starts.
    pub start: Utf16Offset,
    /// Where the range ends.
    pub end: Utf16Offset,
    /// Whether the parts of regular expressions are colored; without it, they are strings like any other (SYNTAX-091).
    pub colorize_regular_expressions: bool,
    /// Whether the parts of JSON in strings are colored; without it, they are strings like any other (SYNTAX-091).
    pub colorize_json: bool,
}

#[cfg(test)]
#[path = "../tests/unit/classify_request.rs"]
mod tests;
