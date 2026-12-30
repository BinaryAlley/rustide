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
    Cancelled,
    /// The directives could not be organized.
    Failed {
        /// Why.
        message: String,
    },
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
