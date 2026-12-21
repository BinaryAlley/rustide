//! The [`SymbolLocation`] type.

use std::path::PathBuf;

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
