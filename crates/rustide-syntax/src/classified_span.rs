//! The [`ClassifiedSpan`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

use crate::Classification;

/// A range of a text and what it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClassifiedSpan {
    /// The text's bytes the classification covers. Whether the offsets count from the text's start or from a line's
    /// start is said where spans are handed out.
    pub range: Range<ByteOffset>,
    /// What the text in the range is.
    pub classification: Classification,
}
