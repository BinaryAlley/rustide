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
        /// The edits, in order and not overlapping, in the offsets of the version the request named, which is the one the
        /// list was asked for. The frontend carries them forward to the present text (COMPLETION-183).
        edits: Vec<DocumentChange>,
        /// Where the caret goes, in the text that the edits make of that version, or `None` after the last edit's text.
        caret: Option<Utf16Offset>,
    },
    /// The request was cancelled, the document is not open, the entry is not in the document's latest list, or the version
    /// is not the one that list was asked for.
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
