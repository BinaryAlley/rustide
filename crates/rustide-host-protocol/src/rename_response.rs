//! The [`RenameResponse`] type.

use crate::{FileEdits, RequestId, Utf16Offset, written_option::deserialize_written_option};

/// Answers a [`crate::RenameRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenameResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: RenameOutcome,
}

/// How a [`crate::RenameRequest`] ended (RENAME-029).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum RenameOutcome {
    /// The edits are known.
    Renamed {
        /// What changes in each file, each once. A host sends at most 10,000 files with 100,000 edits together.
        files: Vec<FileEdits>,
        /// The places whose meaning would change or become unclear. A host sends at most 1,000.
        conflicts: Vec<RenameConflict>,
        /// Whether there are more conflicts than `conflicts` has.
        has_more_conflicts: bool,
    },
    /// The new name cannot be a name.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    InvalidName {},
    /// Nothing at the position can be renamed.
    NotRenamable {
        /// Why.
        reason: RenameObstacle,
        /// The name of the symbol from a library, or `None` where there is no name. A message writes that as `null`.
        #[serde(deserialize_with = "deserialize_written_option")]
        name: Option<String>,
    },
    /// The rename would change more than 100,000 places or 10,000 files.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    TooMany {},
    /// The request was cancelled, or the host does not have the document at the version it asked about.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    Cancelled {},
    /// The edits could not be worked out.
    Failed {
        /// Why, for people.
        message: String,
    },
}

/// Why nothing at a position can be renamed (RENAME-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RenameObstacle {
    /// There is no name, or it means nothing that can be renamed.
    NoName,
    /// The symbol comes from a library, or belongs together with one that does.
    Library,
}

/// A place in the texts before a rename that the new name brings into conflict (RENAME-016).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenameConflict {
    /// The absolute path of the file.
    pub path: String,
    /// Where the place starts.
    pub start: Utf16Offset,
    /// Where the place ends.
    pub end: Utf16Offset,
}
