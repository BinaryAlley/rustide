//! The [`FoundReferences`] type.

use std::{ops::Range, path::Path, sync::Arc};

use rustide_text::ByteOffset;

use crate::{CompletionItemKind, DescriptionPart};

/// A part of what a [`crate::ReferenceSearch`] has found (FINDREF-004, FINDREF-025).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FoundReferences {
    /// The definitions that were not told before and that places from now on belong to, in order.
    pub definitions: Vec<ReferenceDefinition>,
    /// The places, in the order in which they were found.
    pub places: Vec<ReferencePlace>,
}

/// A symbol whose uses a search tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceDefinition {
    /// What its places call it. No two definitions of a search have the same number.
    pub number: u32,
    /// Its label, such as `class Shelf`, as the parts it is colored by, in reading order.
    pub code: Vec<DescriptionPart>,
    /// The kind of symbol, for its icon.
    pub kind: CompletionItemKind,
    /// Where it is declared, or `None` for a symbol of a library.
    pub declaration: Option<DeclarationPlace>,
}

/// Where a symbol is declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclarationPlace {
    /// The file.
    pub path: Arc<Path>,
    /// The line where the name begins, counted from 1.
    pub line: u32,
    /// The column where the name begins, counted from 1 in UTF-16 code units.
    pub column: u32,
}

/// A place in a source file that uses a symbol.
///
/// A search tells up to 100,000 of them, so those of the same project or file share its name or path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferencePlace {
    /// The [`ReferenceDefinition::number`] of the symbol it uses, which was told before or with the place.
    pub definition: u32,
    /// The name of the project it is in, with the target framework behind it where the project has several.
    pub project: Arc<str>,
    /// The file.
    pub path: Arc<Path>,
    /// The line where the name begins, counted from 1.
    pub start_line: u32,
    /// The column where the name begins, counted from 1 in UTF-16 code units.
    pub start_column: u32,
    /// The line behind the last character of the name, counted from 1. It is not before the first one.
    pub end_line: u32,
    /// The column behind the last character of the name, counted from 1 in UTF-16 code units.
    pub end_column: u32,
    /// How it uses the symbol.
    pub kind: ReferenceKind,
    /// The line of code without the white space at its beginning, or of a long line the part around the name, as the parts it is colored by, in reading order.
    pub code: Vec<DescriptionPart>,
    /// Where the name stands in the texts of `code`, joined.
    pub name_in_code: Range<ByteOffset>,
}

/// How a place uses a symbol (FINDREF-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReferenceKind {
    /// Its value is read, or it is called.
    Read,
    /// It is set.
    Write,
    /// It is read and set at once.
    ReadWrite,
    /// An object of it is created.
    Constructor,
    /// Only its name is used, as in a `nameof`.
    Name,
    /// Any other use, such as the type of a variable.
    Other,
}
