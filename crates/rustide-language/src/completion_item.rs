//! The [`CompletionItem`] type.

/// Identifies an item of the latest [`crate::CompletionList`] of a document, for describing or committing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CompletionItemId(u32);

impl CompletionItemId {
    /// Creates the identifier `id`, as the language service numbers its items.
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// Returns the number the language service gave the item.
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// One suggestion of a completion list (COMPLETION-020 to COMPLETION-026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    /// Identifies the item in its list.
    pub id: CompletionItemId,
    /// The name shown, such as `Append` or `Marker` for an attribute class `MarkerAttribute`.
    pub display_text: String,
    /// Shown right after the name, such as `<>` after a generic type's name (COMPLETION-022); empty for most items.
    pub display_suffix: String,
    /// Shown at the right end of the row, such as the namespace of a type from a namespace that is not imported, or a
    /// snippet's title (COMPLETION-023, COMPLETION-024); empty for most items.
    pub secondary_text: String,
    /// The text that the typed word is matched against (COMPLETION-040).
    pub filter_text: String,
    /// The text that orders the item among equally good matches (COMPLETION-030, COMPLETION-031).
    pub sort_text: String,
    /// What the item is, which chooses its icon and its filter button (COMPLETION-120, COMPLETION-160).
    pub kind: CompletionItemKind,
    /// Who may use the item, which chooses its icon's overlay (COMPLETION-121).
    pub accessibility: Accessibility,
    /// Whether the item comes from a namespace the file does not import (COMPLETION-023).
    pub is_from_unimported_namespace: bool,
    /// Whether the position expects this item, such as the type after `new` (COMPLETION-003, COMPLETION-004).
    pub is_preselected: bool,
    /// What committing the item writes.
    pub insertion: CompletionInsertion,
}

/// What committing a [`CompletionItem`] writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionInsertion {
    /// This text replaces the word (COMPLETION-065); the editor writes it at once.
    Text(String),
    /// The edits come from the language service (for example the name and a `using` directive, COMPLETION-023, or a
    /// snippet, COMPLETION-068): see [`crate::LanguageDocument::commit_completion`].
    Complex,
}

/// What a [`CompletionItem`] is (COMPLETION-120). The variants are in the order of the filter bar's buttons
/// (COMPLETION-160).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CompletionItemKind {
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
    /// A member of an enum type.
    EnumMember,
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
    /// Anything else, such as a type parameter or a label; it has no icon of its own and no filter button.
    Other,
}

/// Who may use a [`CompletionItem`] (COMPLETION-025, COMPLETION-121).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Accessibility {
    /// Anyone, or the item has no accessibility (a keyword, a local).
    Public,
    /// The declaring type and the types derived from it.
    Protected,
    /// The declaring assembly.
    Internal,
    /// The declaring type only.
    Private,
}
