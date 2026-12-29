//! The [`ListDeclarationsResponse`] type.

use crate::RequestId;

/// Answers a [`crate::ListDeclarationsRequest`], after the last [`crate::DeclarationsFoundNotification`] of it (GOTOALL-022).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListDeclarationsResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ListDeclarationsOutcome,
}

/// How a [`crate::ListDeclarationsRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ListDeclarationsOutcome {
    /// Everything was told.
    Completed {
        /// The revision of the list that the frontend has now, for the next request.
        revision: u64,
        /// Whether every file with declarations was told, so that a file which was not has none; otherwise only the files that changed since the known
        /// revision.
        is_whole: bool,
    },
    /// The request was cancelled, or no solution is open. What was told is true, but not all.
    Cancelled,
    /// The host could not go on; what was told before stays true.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/list_declarations_response.rs"]
mod tests;
