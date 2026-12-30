//! The [`OrganizeUsingsResponse`] type.

use crate::{DocumentChange, RequestId};

/// Answers a [`crate::OrganizeUsingsRequest`] (USINGS-041).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrganizeUsingsResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: OrganizeUsingsOutcome,
}

/// How a [`crate::OrganizeUsingsRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum OrganizeUsingsOutcome {
    /// The directives were looked at.
    Organized {
        /// The edits, in order and not overlapping, in the offsets of the version the request named. None when nothing has to change.
        edits: Vec<DocumentChange>,
        /// How many directives the edits remove.
        removed_count: u32,
        /// What was not done, each at most once.
        left_undone: Vec<UsingsLeftUndone>,
    },
    /// The request was cancelled, or the host does not have the document at the version it asked about.
    #[serde(deserialize_with = "read_nothing_else")]
    Cancelled,
    /// The directives could not be organized.
    Failed {
        /// Why.
        message: String,
    },
}

/// The fields of an outcome that has none.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(clippy::empty_structs_with_brackets, reason = "a unit struct has no fields for serde to refuse others beside")]
struct NoFields {}

/// Reads the fields of an outcome that has none, since serde lets such a variant come with any.
///
/// # Errors
///
/// Returns that there is a field.
fn read_nothing_else<'de, Source: serde::Deserializer<'de>>(source: Source) -> Result<(), Source::Error> {
    <NoFields as serde::Deserialize>::deserialize(source).map(|NoFields {}| ())
}

/// What was not done with the using directives, and why (USINGS-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UsingsLeftUndone {
    /// None was removed: the file is in no project that the host has loaded.
    NoProject,
    /// None was removed: the project lacks the library with the basic types.
    MissingReferences,
    /// None was removed: the code has errors.
    Errors,
    /// None was removed: the projects of the file need different ones.
    OtherProjects,
    /// Some were not sorted: preprocessor directives stand between them.
    PreprocessorDirectives,
}

#[cfg(test)]
#[path = "../tests/unit/organize_usings_response.rs"]
mod tests;
