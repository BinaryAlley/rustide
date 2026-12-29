//! The [`MergeBlock`] type.

use std::ops::Range;

use crate::{LineIndex, MergeSide};

/// Which versions changed the lines of a [`MergeBlock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MergeBlockKind {
    /// Both, each in its own way, so somebody has to decide.
    Conflict,
    /// Only the incoming version.
    Incoming,
    /// Only the current version.
    Current,
    /// Both in the same way, line endings aside.
    Both,
}

/// Neighboring lines in which a version differs from the text that both started from, with lines between two blocks that all three texts have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeBlock {
    /// Which versions changed the lines.
    pub kind: MergeBlockKind,
    /// The lines in the common text. When there are none, both ends are the line before which the others would be; the same holds for the versions.
    pub common: Range<LineIndex>,
    /// The lines in the incoming version.
    pub incoming: Range<LineIndex>,
    /// The lines in the current version.
    pub current: Range<LineIndex>,
    /// Whether one side of a conflict has no lines here, so that taking both sides makes no sense.
    pub has_deleted_side: bool,
}

impl MergeBlock {
    /// Returns the lines in the version of `side`.
    pub const fn lines(&self, side: MergeSide) -> &Range<LineIndex> {
        match side {
            MergeSide::Incoming => &self.incoming,
            MergeSide::Current => &self.current,
        }
    }

    /// Returns whether somebody can choose to take the lines of `side`: both of a conflict, and otherwise those of the version that brought the change.
    pub const fn offers(&self, side: MergeSide) -> bool {
        match self.kind {
            MergeBlockKind::Conflict => true,
            MergeBlockKind::Incoming | MergeBlockKind::Both => matches!(side, MergeSide::Incoming),
            MergeBlockKind::Current => matches!(side, MergeSide::Current),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/merge_block.rs"]
mod tests;
