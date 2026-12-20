//! The [`SymbolHighlight`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

/// A place in a document that means the same as the name at the caret (SYMHIGH-001).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolHighlight {
    /// Where the name is.
    pub range: Range<ByteOffset>,
    /// Whether it is declared or used there.
    pub kind: SymbolHighlightKind,
}

/// What a [`SymbolHighlight`] does with the symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolHighlightKind {
    /// It declares the symbol.
    Definition,
    /// It uses the symbol.
    Reference,
}
