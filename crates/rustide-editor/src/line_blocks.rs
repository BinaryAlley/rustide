//! Something for every line of a text, in blocks: an edit changes only the blocks of the lines it touches, and copies share the others, so that a background
//! thread can work with a copy while the text is edited.

use std::{mem, ops::Range, sync::Arc, vec};

/// The most lines of a block.
pub(crate) const MAXIMUM_BLOCK_LENGTH: usize = 512;

/// How many lines the blocks have at most that a full one is taken apart into, so that each has room for more.
const SPLIT_BLOCK_LENGTH: usize = 256;

/// Lines that follow each other, with what was worked out from all of them.
pub(crate) trait LineBlock: Clone {
    /// What is kept for a line.
    type Line: Clone;

    /// Creates the block of `lines`.
    fn new(lines: Vec<Self::Line>) -> Self;

    /// Returns how many lines it has.
    fn line_count(&self) -> usize;

    /// Returns the lines.
    fn into_lines(self) -> Vec<Self::Line>;
}

/// Returns the blocks of `lines`. None is empty.
pub(crate) fn blocks_of<Block: LineBlock>(lines: Vec<Block::Line>) -> Vec<Arc<Block>> {
    let mut rebuilding = Rebuilding::new(Vec::new());
    rebuilding.add_blocks(lines, MAXIMUM_BLOCK_LENGTH);
    rebuilding.blocks
}

/// Puts others in the place of lines: each of `changes` has the lines that go, by their places before all changes, and those that come. They are in order and
/// do not overlap.
///
/// The time this takes grows with the number of changes and of blocks, and the blocks that no change touches stay the same.
pub(crate) fn replace_lines<Block: LineBlock, Lines: IntoIterator<Item = Block::Line>>(
    blocks: &mut Vec<Arc<Block>>,
    changes: impl IntoIterator<Item = (Range<usize>, Lines)>,
) {
    let mut rebuilding = Rebuilding::new(mem::take(blocks));
    let mut position = 0_usize;
    for (lines, new_lines) in changes {
        rebuilding.keep(lines.start.saturating_sub(position));
        rebuilding.leave_out(lines.len());
        rebuilding.open.extend(new_lines);
        position = lines.end;
    }
    *blocks = rebuilding.finish();
}

/// Blocks that are being made of old ones.
struct Rebuilding<Block: LineBlock> {
    /// The old blocks that were not looked at yet.
    old: vec::IntoIter<Arc<Block>>,
    /// The lines of the old block before these that were not looked at yet.
    rest: vec::IntoIter<Block::Line>,
    /// The new blocks.
    blocks: Vec<Arc<Block>>,
    /// The lines that come after these and are in no block yet.
    open: Vec<Block::Line>,
}

impl<Block: LineBlock> Rebuilding<Block> {
    /// Begins to make blocks of `old`.
    fn new(old: Vec<Arc<Block>>) -> Self {
        Self { blocks: Vec::with_capacity(old.len()), old: old.into_iter(), rest: Vec::new().into_iter(), open: Vec::new() }
    }

    /// Takes the next `count` old lines over.
    fn keep(&mut self, mut count: usize) {
        loop {
            let taken = count.min(self.rest.len());
            self.open.extend(self.rest.by_ref().take(taken));
            count = count.saturating_sub(taken);
            if count == 0 {
                return;
            }
            let Some(block) = self.old.next() else { return };
            if block.line_count() <= count {
                count = count.saturating_sub(block.line_count());
                self.close();
                self.blocks.push(block);
            } else {
                self.begin(block);
            }
        }
    }

    /// Leaves the next `count` old lines out.
    fn leave_out(&mut self, mut count: usize) {
        loop {
            let left_out = count.min(self.rest.len());
            self.rest.by_ref().take(left_out).for_each(drop);
            count = count.saturating_sub(left_out);
            if count == 0 {
                return;
            }
            let Some(block) = self.old.next() else { return };
            if block.line_count() <= count {
                count = count.saturating_sub(block.line_count());
            } else {
                self.begin(block);
            }
        }
    }

    /// Goes on with the lines of `block`.
    fn begin(&mut self, block: Arc<Block>) {
        if self.open.len() >= SPLIT_BLOCK_LENGTH {
            self.close();
        }
        self.rest = Arc::unwrap_or_clone(block).into_lines().into_iter();
    }

    /// Makes blocks of the open lines.
    fn close(&mut self) {
        let lines = mem::take(&mut self.open);
        let length = if lines.len() > MAXIMUM_BLOCK_LENGTH { lines.len().div_ceil(lines.len().div_ceil(SPLIT_BLOCK_LENGTH)) } else { MAXIMUM_BLOCK_LENGTH };
        self.add_blocks(lines, length);
    }

    /// Adds blocks of `length` lines at most for `lines`.
    fn add_blocks(&mut self, lines: Vec<Block::Line>, length: usize) {
        let mut left = lines.into_iter();
        while left.len() > 0 {
            self.blocks.push(Arc::new(Block::new(left.by_ref().take(length).collect())));
        }
    }

    /// Takes all other old lines over and returns the blocks.
    fn finish(mut self) -> Vec<Arc<Block>> {
        self.open.extend(mem::take(&mut self.rest));
        self.close();
        self.blocks.extend(self.old);
        self.blocks
    }
}

#[cfg(test)]
#[path = "../tests/unit/line_blocks.rs"]
mod tests;
