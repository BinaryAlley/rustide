//! The [`InheritanceMarginItem`] type.

use rustide_text::LineIndex;

use crate::{CompletionItemKind, InheritanceTarget};

/// One declaration with inheritance relationships, or one group of global imports, as the inheritance margin shows it
/// (INHERIT-002, INHERIT-015).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InheritanceMarginItem {
    /// The line the declaration's name begins on, counted from 0; for global imports the line of the file's first `using` directive, or line 0 when it has
    /// none.
    pub line: LineIndex,
    /// The declaration's name, or the name of a global imports group (INHERIT-023).
    pub name: String,
    /// What the declaration is, which chooses its icon when the list names several declarations on one line, or `CompletionItemKind::Namespace` for a global
    /// imports group.
    pub kind: CompletionItemKind,
    /// The heading of a global imports group, or `None` for a declaration (INHERIT-022).
    pub title: Option<String>,
    /// What the declaration is related to, in the order in which the list shows them (INHERIT-012).
    pub targets: Vec<InheritanceTarget>,
}
