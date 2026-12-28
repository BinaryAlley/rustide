//! The [`RenamePlacesResponse`] type.

use crate::{FilePlaces, RenameObstacle, RequestId, Utf16Offset, written_option::deserialize_written_option};

/// Answers a [`crate::RenamePlacesRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenamePlacesResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: RenamePlacesOutcome,
}

/// How a [`crate::RenamePlacesRequest`] ended (RENAME-027).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum RenamePlacesOutcome {
    /// The symbol can be renamed.
    Found {
        /// Its present name, without `@`.
        name: String,
        /// Where the name starts at the position asked about.
        start: Utf16Offset,
        /// Where the name ends there.
        end: Utf16Offset,
        /// Whether there are other methods of the name that can be renamed too.
        overloads: RenameOverloads,
        /// Whether the type has the name of the file asked about, or `None` for anything but a type. A message writes that as `null`.
        #[serde(deserialize_with = "deserialize_written_option")]
        type_file: Option<RenameTypeFile>,
        /// The files that would change, each once. A host sends at most 10,000 files with 100,000 places together.
        files: Vec<FilePlaces>,
    },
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
    /// The places could not be found.
    Failed {
        /// Why, for people.
        message: String,
    },
}

/// What is known about the other methods of the same name in the type (RENAME-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RenameOverloads {
    /// There are none.
    None,
    /// They are renamed too when the request says so.
    Optional,
    /// The name stands for all of them, so they are always renamed too.
    Always,
}

/// How the name of a type compares with that of its file (RENAME-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RenameTypeFile {
    /// The file has the name of the type.
    Same,
    /// The file has another name.
    Different,
}
