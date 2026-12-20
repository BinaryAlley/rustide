//! The [`HighlightSymbolRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host for the places in an open document that mean the same as the name at a position (SYMHIGH-030).
///
/// The host answers with one [`crate::HighlightSymbolResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HighlightSymbolRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// A place in the name or directly behind it.
    pub position: Utf16Offset,
}

#[cfg(test)]
#[path = "../tests/unit/highlight_symbol_request.rs"]
mod tests;
