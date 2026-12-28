//! The [`FilePlaces`] type.

use crate::{Utf16Offset, written_option::deserialize_written_option};

/// The places in one file that a rename would change (RENAME-027).
///
/// One of `version` and `text_hash` says which text is meant (RENAME-030). An entry with both or neither can be read, but not used.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FilePlaces {
    /// The absolute path of the file.
    pub path: String,
    /// The version of the open document that the places are in, or `None` for a file that is not open. A message writes that as `null`.
    #[serde(deserialize_with = "deserialize_written_option")]
    pub version: Option<u64>,
    /// The SHA-256 of the text that the places are in, in UTF-8 and as lower-case hexadecimal, or `None` for an open document. A message writes that as
    /// `null`.
    #[serde(deserialize_with = "deserialize_written_option")]
    pub text_hash: Option<String>,
    /// The places, in order and not overlapping.
    pub places: Vec<RenamePlace>,
}

/// A place where the name stands that a rename would change, with its `@` if it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenamePlace {
    /// Where the name starts.
    pub start: Utf16Offset,
    /// Where the name ends.
    pub end: Utf16Offset,
    /// What the name is part of.
    pub kind: RenamePlaceKind,
}

/// What the name at a [`RenamePlace`] is part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RenamePlaceKind {
    /// Code, or a reference in a documentation comment.
    Code,
    /// The words of a comment.
    Comment,
    /// A string.
    String,
}
