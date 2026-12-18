//! The [`DocumentChange`] type.

use crate::Utf16Offset;

/// One replaced range of a document's text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentChange {
    /// Where the replaced range starts, in the text before the change.
    pub start: Utf16Offset,
    /// Where the replaced range ends, in the text before the change.
    pub end: Utf16Offset,
    /// The text that replaces it.
    pub text: String,
}

#[cfg(test)]
#[path = "../tests/unit/document_change.rs"]
mod tests;
