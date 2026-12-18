//! The [`CompletionCommitResponse`] type.

use crate::{DocumentChange, RequestId, Utf16Offset};

/// Answers a [`crate::CompletionCommitRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionCommitResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: CompletionCommitOutcome,
}

/// How a [`crate::CompletionCommitRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum CompletionCommitOutcome {
    /// The edits that commit the entry.
    Committed {
        /// The edits, in order and not overlapping, in the offsets of the version the request named.
        edits: Vec<DocumentChange>,
        /// Where the caret goes, in the edited text, or `None` after the last edit's text.
        caret: Option<Utf16Offset>,
    },
    /// The request was cancelled, the host no longer has the version, or the entry is no longer in the latest list.
    Cancelled,
    /// The edits could not be made.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/completion_commit_response.rs"]
mod tests;
