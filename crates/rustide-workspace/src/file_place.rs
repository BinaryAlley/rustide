//! The [`FilePlace`] type.

use std::path::PathBuf;

use crate::SourcePosition;

/// The place in a file that a message of the output names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FilePlace {
    /// The file.
    pub path: PathBuf,
    /// The line, counted from 1.
    pub line: u32,
    /// The column, counted from 1 in UTF-16 units, if the message names one.
    pub column: Option<u32>,
}

impl FilePlace {
    /// Returns the line and the column.
    pub const fn position(&self) -> SourcePosition {
        SourcePosition { line: self.line, column: self.column }
    }
}
