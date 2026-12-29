//! The [`TakenSides`] type.

use rustide_text::{MergeBlock, MergeSide};

/// Which sides of a block are in the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TakenSides {
    /// None, so the common text is there, or what was written by hand.
    #[default]
    Nothing,
    /// This one.
    One(MergeSide),
    /// Both, with this one on top.
    BothFrom(MergeSide),
}

impl TakenSides {
    /// Returns whether `side` is taken.
    pub fn has(self, side: MergeSide) -> bool {
        match self {
            Self::Nothing => false,
            Self::One(taken) => taken == side,
            Self::BothFrom(_) => true,
        }
    }

    /// Returns the sides that are taken, the upper one first.
    pub fn in_order(self) -> Vec<MergeSide> {
        match self {
            Self::Nothing => Vec::new(),
            Self::One(side) => vec![side],
            Self::BothFrom(first) => vec![first, first.other()],
        }
    }

    /// Returns what is taken after a click on the box of `side` in `block`: a side that is ticked goes, and one that is not comes last, or in the place of the
    /// other one when one of them has no lines (MERGEEDITOR-031 to MERGEEDITOR-035).
    pub(crate) fn toggled(self, side: MergeSide, block: &MergeBlock) -> Self {
        match self {
            Self::Nothing => Self::One(side),
            Self::One(taken) if taken == side => Self::Nothing,
            Self::One(_) if block.has_deleted_side => Self::One(side),
            Self::One(taken) => Self::BothFrom(taken),
            Self::BothFrom(_) => Self::One(side.other()),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/taken_sides.rs"]
mod tests;
