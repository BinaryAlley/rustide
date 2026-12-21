//! The [`InheritancePlace`] type.

use std::path::PathBuf;

use rustide_text::LineIndex;

use crate::Utf16Column;

/// Where an inheritance target is declared in a source file of the solution (INHERIT-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InheritancePlace {
    /// The absolute path of the file the target is declared in.
    pub path: PathBuf,
    /// The line the target's declaration begins on, counted from 0.
    pub line: LineIndex,
    /// The column the target's declaration begins at, in UTF-16 code units of the line counted from 0.
    pub column: Utf16Column,
}
