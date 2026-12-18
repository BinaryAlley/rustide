//! The [`CompletionCommitRequest`] type.

use crate::RequestId;

/// Asks the host for the edits that commit an entry of a document's latest completion list, for an entry with no
/// insertion text.
///
/// The host answers with one [`crate::CompletionCommitResponse`], cancelled when it no longer has the version or the
/// entry is no longer in the document's latest list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionCommitRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the edits are to apply to.
    pub version: u64,
    /// The entry's identifier.
    pub entry_id: u32,
    /// The character the user typed to commit, or `None` for Tab, Enter or a double click.
    pub commit_character: Option<char>,
}

#[cfg(test)]
#[path = "../tests/unit/completion_commit_request.rs"]
mod tests;
