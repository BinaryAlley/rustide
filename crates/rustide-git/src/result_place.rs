//! Going from block to block in the result of a merge: the [`ResultPlace`] that somebody starts from, and where to (MERGEEDITOR-050).

/// Where a caret is in the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultPlace {
    /// In the block with this number, counted from 0.
    InBlock(usize),
    /// In the unchanged lines above the block with this number, or below the last one.
    AboveBlock(usize),
}

/// Which way somebody goes through the blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockDirection {
    /// Up.
    Previous,
    /// Down.
    Next,
}

/// Which blocks somebody goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockChoice {
    /// All of them.
    Every,
    /// The conflicts, the decided ones too.
    Conflicts,
}
