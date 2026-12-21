//! The [`InheritanceMarginRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host for the declarations in a range of an open document that take part in an inheritance relationship, and
/// their targets (INHERIT-031).
///
/// The host answers with one [`crate::InheritanceMarginResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InheritanceMarginRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the range refers to.
    pub version: u64,
    /// Where the range starts, in UTF-16 code units.
    pub start: Utf16Offset,
    /// Where the range ends, in UTF-16 code units.
    pub end: Utf16Offset,
    /// Whether the global imports in scope at the top of the document are listed too.
    pub include_global_imports: bool,
}

#[cfg(test)]
#[path = "../tests/unit/inheritance_margin_request.rs"]
mod tests;
