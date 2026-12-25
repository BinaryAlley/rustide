//! The [`CompletionRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host for the completion list at a position of an open document (specs/editor/completion-list.md).
///
/// The host answers with one [`crate::CompletionResponse`]. The list it gives replaces the document's previous one.
/// An answer without a list leaves the previous one the document's latest, so its entries can still be committed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// The caret's position.
    pub position: Utf16Offset,
    /// What made the frontend ask.
    pub trigger: CompletionTrigger,
}

/// What made the frontend ask for a completion list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum CompletionTrigger {
    /// The user asked for the list (Complete Word, List Members).
    Invoked,
    /// The user typed a character just before the position.
    Typed {
        /// The character.
        character: char,
    },
}

#[cfg(test)]
#[path = "../tests/unit/completion_request.rs"]
mod tests;
