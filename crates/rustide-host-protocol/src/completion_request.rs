//! The [`CompletionRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host for the completion list at a position of an open document (specs/editor/completion-list.md).
///
/// The host answers with one [`crate::CompletionResponse`]. The list it gives replaces the document's previous one.
/// An answer without a list leaves the previous one the document's latest, so its entries can still be committed.
///
/// With an [`Self::input`] it asks for the list of a text that is in no document, completed as if it stood at the position, where a program is paused
/// (specs/debugger/immediate.md, IMMEDIATE-030 to IMMEDIATE-033). The answer is the same message, with these differences:
///
/// - `start` and `end` of the list are offsets in the text of the input.
/// - The names are those that an expression at the position can use, without the ones that the statement there or one below it declares. Every entry has its
///   `insertion_text`; that of a type whose namespace is not imported begins with the namespace.
/// - The list does not replace the document's latest one. The host keeps the latest list of an input beside it, and no entry of one has the identifier of an
///   entry of the other. A [`crate::CompletionDescriptionRequest`] describes the entries of both; a [`crate::CompletionCommitRequest`] for an entry of an input
///   is answered as cancelled.
/// - A position in no body gives a completed list without entries.
/// - It fails when the position is behind the end of the document, when the caret is behind the end of the input or between the two halves of a character, and
///   when the input has more than 65,536 characters or is nested deeper than 500 levels. The message repeats nothing of the input.
///
/// Neither the document nor what is answered about it later changes through an input.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// The caret's position, or with an input the place where the statement begins that the program is paused at, or that a call further up returns to.
    pub position: Utf16Offset,
    /// What made the frontend ask.
    pub trigger: CompletionTrigger,
    /// The text to complete as if it stood at the position, or `None` to complete the document itself. It is left out of the JSON then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<CompletionInput>,
}

/// A text that is in no document, such as the last line of the Immediate window, and the caret in it (IMMEDIATE-030).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionInput {
    /// The text, of one line or several, which are statements that follow each other.
    pub text: String,
    /// The caret's position in the text.
    pub caret: Utf16Offset,
}

/// What made the frontend ask for a completion list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum CompletionTrigger {
    /// The user asked for the list (Complete Word, List Members).
    Invoked,
    /// The user typed a character just before the position, or before the caret of the input.
    Typed {
        /// The character.
        character: char,
    },
}

#[cfg(test)]
#[path = "../tests/unit/completion_request.rs"]
mod tests;
