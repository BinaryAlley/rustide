//! The [`CompletionDescription`] type.

use rustide_syntax::Classification;

/// What the description box beside the completion list shows for an item (COMPLETION-143 to COMPLETION-147).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionDescription {
    /// The text, in order; a part's text may hold line breaks, which start new lines of the box.
    pub parts: Vec<DescriptionPart>,
}

/// A piece of a [`CompletionDescription`], of a section of a [`crate::SymbolInformation`] or of the code of a [`crate::SymbolLocation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescriptionPart {
    /// The text.
    pub text: String,
    /// How the piece is colored as code, such as a keyword or a class name in the signature; `None` for plain text.
    pub classification: Option<Classification>,
}
