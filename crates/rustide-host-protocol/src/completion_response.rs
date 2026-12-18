//! The [`CompletionResponse`] type.

use crate::{RequestId, Utf16Offset};

/// Answers a [`crate::CompletionRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: CompletionOutcome,
}

/// How a [`crate::CompletionRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum CompletionOutcome {
    /// The list at the position; no entries when nothing is offered there, so the list does not open.
    Completed {
        /// Where the word the list completes starts.
        start: Utf16Offset,
        /// Where it ends.
        end: Utf16Offset,
        /// The suggestions, in no particular order.
        entries: Vec<CompletionEntry>,
        /// Whether the position asks for suggestion mode, such as while naming a new local.
        is_suggestion_mode_required: bool,
    },
    /// The request was cancelled, or the host no longer has the version it asked about.
    Cancelled,
    /// The list could not be made.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// One suggestion of a completion list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionEntry {
    /// Identifies the entry for describing or committing it; unique among every list of the document, so an entry of
    /// a replaced list is never mistaken for one of the latest.
    pub id: u32,
    /// The name shown.
    pub display_text: String,
    /// Shown right after the name, such as `<>` after a generic type's name; empty for most entries.
    pub display_suffix: String,
    /// Shown at the right end of the row, such as a namespace or a snippet's title; empty for most entries.
    pub secondary_text: String,
    /// The text the typed word is matched against.
    pub filter_text: String,
    /// The text that orders the entry among equally good matches.
    pub sort_text: String,
    /// What the entry is.
    pub kind: CompletionEntryKind,
    /// Who may use it.
    pub accessibility: EntryAccessibility,
    /// Whether it comes from a namespace the document does not import.
    pub is_from_unimported_namespace: bool,
    /// Whether the position expects it, such as the type after `new`.
    pub is_preselected: bool,
    /// The text that replaces the word on commit, or `None` when committing needs a
    /// [`crate::CompletionCommitRequest`].
    pub insertion_text: Option<String>,
}

/// What a [`CompletionEntry`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompletionEntryKind {
    /// A namespace.
    Namespace,
    /// A class or a record class.
    Class,
    /// A structure or a record structure.
    Structure,
    /// An interface.
    Interface,
    /// An enum type.
    Enum,
    /// A delegate type.
    Delegate,
    /// A constant.
    Constant,
    /// A field.
    Field,
    /// An event.
    Event,
    /// A property.
    Property,
    /// A method.
    Method,
    /// An extension method.
    ExtensionMethod,
    /// A local variable or a parameter.
    LocalOrParameter,
    /// A keyword.
    Keyword,
    /// A snippet.
    Snippet,
    /// A member of an enum type.
    EnumMember,
    /// Anything else.
    Other,
}

/// Who may use a [`CompletionEntry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryAccessibility {
    /// Anyone, or the entry has no accessibility.
    Public,
    /// The declaring type and the types derived from it.
    Protected,
    /// The declaring assembly.
    Internal,
    /// The declaring type only.
    Private,
}

#[cfg(test)]
#[path = "../tests/unit/completion_response.rs"]
mod tests;
