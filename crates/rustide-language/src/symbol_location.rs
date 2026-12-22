//! The [`SymbolLocation`] type.

use std::path::PathBuf;

use crate::DescriptionPart;

/// A place in a source file that a symbol is at (GODEF-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolLocation {
    /// The file.
    pub path: PathBuf,
    /// The line where the name begins, counted from 1.
    pub start_line: u32,
    /// The column where the name begins, counted from 1 in UTF-16 code units.
    pub start_column: u32,
    /// The line behind the last character of the name, counted from 1.
    pub end_line: u32,
    /// The column behind the last character of the name, counted from 1 in UTF-16 code units.
    pub end_column: u32,
    /// The declaration's label shown in the results list, such as `class Shelf` (GODEF-011), as the parts it is colored by, in reading order (GODEF-015).
    /// The label a person reads is the texts of the parts, joined.
    pub code: Vec<DescriptionPart>,
}

/// The answer to a request for symbol locations (GODEF-006).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SymbolLocations {
    /// The short name of the symbol at the position, empty when there is none.
    pub symbol: String,
    /// The places, in order; none where there is no symbol or no destination.
    pub locations: Vec<SymbolLocation>,
}

/// Which places to find for the symbol at a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolRelation {
    /// Where it is declared (GODEF-002).
    Definition,
    /// The base type, base member or interface member it stands on (GODEF-003).
    Base,
    /// What implements, overrides or derives from it (GODEF-004).
    Implementation,
}
