//! The [`SymbolInformation`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

use crate::{Accessibility, CompletionItemKind, DescriptionPart};

/// What a language service tells about the name at a place in a document (SYMINFO-010 to SYMINFO-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolInformation {
    /// The name that it is about, which the place asked for is in or directly behind.
    pub range: Range<ByteOffset>,
    /// What the symbol is, which chooses the icon before the signature; `None` for no icon.
    pub kind: Option<CompletionItemKind>,
    /// Who may use it, drawn over the icon; `None` for what has no accessibility, such as a local variable.
    pub accessibility: Option<Accessibility>,
    /// What to show, in this order.
    pub sections: Vec<InformationSection>,
}

/// A part of a [`SymbolInformation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InformationSection {
    /// What the section tells, which decides where it stands.
    pub kind: InformationSectionKind,
    /// The text, in order; a part's text may hold line breaks, which start new lines of the box.
    pub parts: Vec<DescriptionPart>,
}

/// What an [`InformationSection`] tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InformationSectionKind {
    /// What the symbol is, as code (SYMINFO-010).
    Signature,
    /// The summary of its documentation, directly below the signature (SYMINFO-011).
    Documentation,
    /// The remarks of its documentation, which the user can leave out (SYMINFO-013).
    Remarks,
    /// Anything else, such as what it returns and whether it may be null (SYMINFO-012).
    More,
    /// An error, a warning or a message about the name, which the editor adds behind everything that a language service tells (DIAG-030).
    Diagnostic,
}
