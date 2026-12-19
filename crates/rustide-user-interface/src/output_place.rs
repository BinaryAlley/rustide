//! The [`OutputPlace`] type.

/// A place in the text of an output: before a character of one of its lines, or at the line's end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct OutputPlace {
    /// The index of the line in the snapshot that the place was worked out for.
    pub line: usize,
    /// The byte in the line's text.
    pub offset: usize,
}
