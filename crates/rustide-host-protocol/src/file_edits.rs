//! The [`FileEdits`] type.

use crate::{DocumentChange, written_option::deserialize_written_option};

/// What a change of several files does to one of them (RENAME-029).
///
/// One of `version` and `text_hash` says which text is meant (RENAME-030). An entry with both or neither can be read, but not used.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileEdits {
    /// The absolute path of the file.
    pub path: String,
    /// The version of the open document that the edits are for, or `None` for a file that is not open. A message writes that as `null`.
    #[serde(deserialize_with = "deserialize_written_option")]
    pub version: Option<u64>,
    /// The SHA-256 of the text that the edits are for, in UTF-8 and as lower-case hexadecimal, or `None` for an open document. A message writes that as
    /// `null`.
    #[serde(deserialize_with = "deserialize_written_option")]
    pub text_hash: Option<String>,
    /// The edits, in order and not overlapping.
    pub edits: Vec<DocumentChange>,
}

#[cfg(test)]
#[path = "../tests/unit/file_edits.rs"]
mod tests;
