//! The [`InheritanceMarginResponse`] type.

use crate::{CompletionEntryKind, RequestId};

/// Answers an [`crate::InheritanceMarginRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InheritanceMarginResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: InheritanceMarginOutcome,
}

/// How an [`crate::InheritanceMarginRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum InheritanceMarginOutcome {
    /// The declarations with relationships in the range were found.
    Completed {
        /// The declarations, each on its line, in the order of the text; empty when there are none.
        items: Vec<InheritanceMarginItem>,
    },
    /// The request was cancelled, or the host no longer has the version it asked about.
    Cancelled,
    /// The relationships could not be found.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// One declaration with inheritance relationships, or one group of global imports.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InheritanceMarginItem {
    /// The line the declaration's name begins on, counted from 1.
    pub line: u32,
    /// The declaration's name, or the name of a global imports group.
    pub name: String,
    /// What the declaration is, or `namespace` for a global imports group, as a kind of the completion list.
    pub kind: CompletionEntryKind,
    /// The heading of a global imports group, or `None` for a declaration.
    pub title: Option<String>,
    /// What the declaration is related to, in the order in which the list shows them.
    pub targets: Vec<InheritanceTarget>,
}

/// Something a declaration is related to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InheritanceTarget {
    /// How the target relates to the declaration.
    pub relationship: InheritanceRelationship,
    /// The target's name, written without a namespace.
    pub name: String,
    /// What the target is, as a kind of the completion list.
    pub kind: CompletionEntryKind,
    /// The absolute path of the file the target is declared in, or `None` when its declaration is not in the source files.
    pub path: Option<String>,
    /// The line the target's declaration begins on, counted from 1, or `None` when it has no source declaration.
    pub line: Option<u32>,
    /// The column the target's declaration begins at, counted from 1 in UTF-16 code units, or `None` when it has no
    /// source declaration.
    pub column: Option<u32>,
}

/// How a target relates to the declaration it is listed under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InheritanceRelationship {
    /// An interface a class or struct implements.
    ImplementedInterface,
    /// A base class or struct.
    BaseType,
    /// A class or struct that derives from this type.
    DerivedType,
    /// An interface this interface inherits from.
    InheritedInterface,
    /// A class, struct or interface that implements this interface.
    ImplementingType,
    /// An interface member this member implements.
    ImplementedMember,
    /// A member of a base type that this member overrides.
    OverriddenMember,
    /// A member of a derived type that overrides this member.
    OverridingMember,
    /// A member that implements this interface member.
    ImplementingMember,
    /// A global import in scope at the top of the document.
    InheritedImport,
}

#[cfg(test)]
#[path = "../tests/unit/inheritance_margin_response.rs"]
mod tests;
