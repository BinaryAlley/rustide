//! The [`QuickActionsResponse`] type.

use crate::{FixAllScope, QuickActionListId, QuickActionNumber, RequestId, Utf16Offset, written_option::deserialize_written_option};

/// Answers a [`crate::QuickActionsRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuickActionsResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: QuickActionsOutcome,
}

/// How a [`crate::QuickActionsRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum QuickActionsOutcome {
    /// The actions are known.
    Listed {
        /// The number of the list, by which [`crate::QuickActionChangesRequest`] refers to it.
        list: QuickActionListId,
        /// The actions in the order of the menu, none when nothing is offered. A host sends at most 200, children counted, in at most three levels.
        actions: Vec<QuickAction>,
    },
    /// The request was cancelled, or the host does not have the document at the version it asked about.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    Cancelled {},
    /// The actions could not be found.
    Failed {
        /// Why, for people.
        message: String,
    },
}

/// Something that the language offers to change at a place.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuickAction {
    /// Its number in the list.
    pub action: QuickActionNumber,
    /// What it does, in the words of the language service. A host sends at most 1,000 UTF-16 code units.
    pub title: String,
    /// The number of its group, which is the same for neighbors without a line between them.
    pub group: u32,
    /// What it is for.
    pub kind: QuickActionKind,
    /// What it fixes, or `None` for a refactoring. A message writes that as `null`.
    #[serde(deserialize_with = "deserialize_written_option")]
    pub diagnostic: Option<QuickActionDiagnostic>,
    /// Where it can fix everything that is the same, empty when it cannot.
    pub fix_all_scopes: Vec<FixAllScope>,
    /// The actions of its submenu. An action that has some only opens the submenu.
    pub children: Vec<Self>,
}

/// What a [`QuickAction`] is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuickActionKind {
    /// It fixes an error.
    Error,
    /// It fixes a warning.
    Warning,
    /// It follows a suggestion.
    Suggestion,
    /// It rewrites code that is fine.
    Refactoring,
}

/// The diagnostic that a [`QuickAction`] fixes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuickActionDiagnostic {
    /// Its id, such as `CS0246`.
    pub id: String,
    /// What is wrong, in the words of the compiler. A host sends at most 10,000 UTF-16 code units.
    pub message: String,
    /// Where its place starts.
    pub start: Utf16Offset,
    /// Where its place ends.
    pub end: Utf16Offset,
}
