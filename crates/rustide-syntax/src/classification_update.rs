//! The [`ClassificationUpdate`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

use crate::ClassifiedSpan;

/// New classifications for part of a text: the spans in `range` replace every span the receiver held there.
///
/// The spans are in order, do not overlap, and lie inside `range`; text in `range` that no span covers has no
/// classification. Offsets count from the start of the text the update was worked out for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClassificationUpdate {
    /// The part of the text whose classifications are replaced.
    pub range: Range<ByteOffset>,
    /// The classified spans in `range`.
    pub spans: Vec<ClassifiedSpan>,
}
