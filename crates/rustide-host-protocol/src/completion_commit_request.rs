//! The [`CompletionCommitRequest`] type.

use crate::RequestId;

/// Asks the host for the edits that commit an entry of a document's latest completion list, for an entry with no
/// insertion text.
///
/// An entry is committed for the text its list was made for: the host makes the change on the document it keeps with the
/// list, whatever was typed since. It answers with one [`crate::CompletionCommitResponse`], cancelled when the document
/// is not open, the entry is not in the document's latest list, or the version is not the one that list was asked for.
/// Closing the document drops its list, also when the document is opened again (COMPLETION-183).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionCommitRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text that the entry's list was asked for, which is not always the present one: the
    /// [`crate::CompletionRequest::version`] of that request.
    pub version: u64,
    /// The entry's identifier.
    pub entry_id: u32,
    /// The character the user typed to commit, or `None` for Tab, Enter or a double click.
    pub commit_character: Option<char>,
}

#[cfg(test)]
#[path = "../tests/unit/completion_commit_request.rs"]
mod tests;
