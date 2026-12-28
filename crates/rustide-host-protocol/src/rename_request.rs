//! The [`RenameRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host for the edits that give the symbol at a position of an open document a new name (RENAME-028).
///
/// It answers with one [`crate::RenameResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenameRequest {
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
    /// The new name, without `@` and without white space around it, of at most 512 UTF-16 code units.
    pub new_name: String,
}
