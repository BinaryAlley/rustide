//! The [`VersionedSpan`] type.

use std::ops::Range;

use rustide_syntax::{Classification, ClassifiedSpan};
use rustide_text::{ByteOffset, TextVersion};

/// A classified piece of a text, with the version of the text that it has been classified so since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionedSpan {
    /// Where the piece is.
    pub range: Range<ByteOffset>,
    /// What it is.
    pub classification: Classification,
    /// The first version that this was said of. It stays while the piece moves with its text and is classified the same again.
    pub version: TextVersion,
}

impl VersionedSpan {
    /// Returns the same for the piece at `range`.
    pub(crate) const fn at(&self, range: Range<ByteOffset>) -> Self {
        Self { range, classification: self.classification, version: self.version }
    }

    /// Returns the piece at `range` without the version.
    pub(crate) const fn classified_at(&self, range: Range<ByteOffset>) -> ClassifiedSpan {
        ClassifiedSpan { range, classification: self.classification }
    }
}
