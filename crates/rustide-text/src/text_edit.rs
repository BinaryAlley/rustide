//! The [`TextEdit`] type.

use std::ops::Range;

use crate::ByteOffset;

/// A change to a text: the bytes in `range` are replaced by `text`. Inserting has an empty range; deleting has empty
/// text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextEdit {
    /// The bytes replaced, in the text before the change.
    pub range: Range<ByteOffset>,
    /// The text put in their place.
    pub text: String,
}

impl TextEdit {
    /// Creates an edit replacing `range` with `text`.
    pub fn new(range: Range<ByteOffset>, text: impl Into<String>) -> Self {
        Self { range, text: text.into() }
    }

    /// Creates an edit inserting `text` at `offset`.
    pub fn insert(offset: ByteOffset, text: impl Into<String>) -> Self {
        Self::new(offset..offset, text)
    }

    /// Creates an edit deleting `range`.
    pub fn delete(range: Range<ByteOffset>) -> Self {
        Self::new(range, String::new())
    }
}
