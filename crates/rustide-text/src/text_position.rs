//! The [`TextPosition`] type.

use crate::{ByteOffset, LineIndex};

/// A position in a text as a line and the bytes before it on that line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TextPosition {
    /// The line.
    pub line: LineIndex,
    /// The bytes between the start of the line and the position.
    pub offset_in_line: ByteOffset,
}

impl TextPosition {
    /// Creates the position `offset_in_line` bytes into `line`.
    pub const fn new(line: LineIndex, offset_in_line: ByteOffset) -> Self {
        Self { line, offset_in_line }
    }
}
