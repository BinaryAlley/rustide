//! The [`DeclarationsFoundNotification`] type.

use crate::{CompletionEntryKind, RequestId};

/// Tells a batch of what a [`crate::ListDeclarationsRequest`] has found (GOTOALL-022). Each file is told whole and once in a request.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeclarationsFoundNotification {
    /// The request the batch belongs to.
    pub request_id: RequestId,
    /// The files, each in place of what was known of it.
    pub files: Vec<DeclaringFile>,
}

/// What a source file declares.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeclaringFile {
    /// The absolute path of the file.
    pub path: String,
    /// Its types and members in the order of the text. None when the file declares nothing any more or no longer belongs to the solution.
    pub declarations: Vec<Declaration>,
}

/// A type or a member of a type, where a file declares it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Declaration {
    /// Its short name, such as `Add`. A constructor has the name of its type.
    pub name: String,
    /// What a person reads behind the name: the type parameters and the types of the parameters, such as `(string, int)`; empty when there are none.
    pub signature: String,
    /// The types around it, the outermost first, with a dot between them; empty for a type that is in none.
    pub container: String,
    /// The kind of symbol, for its icon. It also says whether it is a type: a class, a structure, an interface, an enum type or a delegate type.
    pub icon: CompletionEntryKind,
    /// The line where its name begins, counted from 1.
    pub line: u32,
    /// The column where its name begins, counted from 1 in UTF-16 code units.
    pub column: u32,
}

#[cfg(test)]
#[path = "../tests/unit/declarations_found_notification.rs"]
mod tests;
