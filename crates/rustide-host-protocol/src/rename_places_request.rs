//! The [`RenamePlacesRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host what a rename of the symbol at a position of an open document would change (RENAME-026).
///
/// It answers with one [`crate::RenamePlacesResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenamePlacesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// A place in the name or directly behind it.
    pub position: Utf16Offset,
    /// Whether the other methods of the same name in the type are renamed too (RENAME-009).
    pub include_overloads: bool,
    /// Whether the name is renamed in comments too.
    pub include_comments: bool,
    /// Whether the name is renamed in strings too.
    pub include_strings: bool,
}
