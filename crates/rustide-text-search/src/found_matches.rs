//! The [`FoundMatches`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

/// The most matches that one search keeps.
pub const MAXIMUM_MATCH_COUNT: usize = 1_000_000;

/// What a search in a text has found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundMatches {
    /// Where the matches are, in the order of the text: up to [`MAXIMUM_MATCH_COUNT`], none over another.
    pub ranges: Vec<Range<ByteOffset>>,
    /// Whether there are more after the last of them.
    pub has_more: bool,
}
