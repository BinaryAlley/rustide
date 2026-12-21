//! The [`InheritanceTarget`] type.

use crate::{CompletionItemKind, InheritancePlace, InheritanceRelationship};

/// Something a declaration is related to, as the inheritance margin lists it (INHERIT-012).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InheritanceTarget {
    /// How the target relates to the declaration it is listed under.
    pub relationship: InheritanceRelationship,
    /// The target's name, written without a namespace.
    pub name: String,
    /// What the target is, which chooses its icon in the list.
    pub kind: CompletionItemKind,
    /// Where the target is declared when it is in the source files; `None` when its declaration is not, so it cannot be chosen (INHERIT-013).
    pub place: Option<InheritancePlace>,
}
