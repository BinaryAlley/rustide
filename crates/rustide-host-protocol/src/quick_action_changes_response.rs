//! The [`QuickActionChangesResponse`] type.

use crate::{FileEdits, RequestId, Utf16Offset, written_option::deserialize_written_option};

/// Answers a [`crate::QuickActionChangesRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuickActionChangesResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: QuickActionChangesOutcome,
}

/// How a [`crate::QuickActionChangesRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum QuickActionChangesOutcome {
    /// The action changes texts.
    Changes {
        /// What changes in each file. A host sends at most 10,000 files with 100,000 edits together.
        files: Vec<FileEdits>,
        /// What the language service warns of, such as that the code may mean something else afterwards. A host sends at most 20.
        warnings: Vec<String>,
        /// The name that the user may want to choose next, or `None` when there is none. A message writes that as `null`.
        #[serde(deserialize_with = "deserialize_written_option")]
        new_name: Option<NewNamePlace>,
    },
    /// The code stays as it is.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    Nothing {},
    /// The action does something that is not supported.
    NotPossible {
        /// What that is.
        reason: QuickActionObstacle,
    },
    /// The list or the action is not known any more, or the solution has changed since the list was made.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    Expired {},
    /// The request was cancelled, or the host does not have the document at the version it asked about.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    Cancelled {},
    /// The changes could not be worked out.
    Failed {
        /// Why, for people.
        message: String,
    },
}

/// Why the changes of a quick action cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuickActionObstacle {
    /// It would make, remove or rename files.
    Files,
    /// It would change a project, its references or a file that is not C#.
    Project,
    /// It does something besides changing the solution.
    Other,
    /// It would change too much.
    TooMany,
}

/// A name that a quick action made and that the user may want to choose.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewNamePlace {
    /// The absolute path of the file that has the name.
    pub path: String,
    /// Where the name is, in the text after the change.
    pub position: Utf16Offset,
}
