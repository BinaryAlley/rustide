//! The [`TypingOverSelection`] type.

/// What a typed character that opens a pair does with the text that is selected (EDITOR-124).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TypingOverSelection {
    /// The pair goes around the selected text.
    #[default]
    Surrounds,
    /// The character takes the place of the selected text, as any other does.
    Replaces,
}
