//! The [`BlockList`] type.

use std::{ops::Range, sync::Arc};

/// How many items a block holds.
const BLOCK_LENGTH: usize = 512;

/// A list that only grows at its end and that a clone shares, however long it is, until one of the two changes. A change copies the block that the item is in
/// when somebody shares it, and never the other items, so keeping a clone of the list in every frame costs little.
#[derive(Debug, Clone)]
pub(crate) struct BlockList<T> {
    /// The items in blocks, of which only the last can have room left.
    #[expect(clippy::rc_buffer, reason = "the blocks grow in place while nobody shares them, which a shared slice cannot")]
    blocks: Arc<Vec<Arc<Vec<T>>>>,
    /// How many items there are.
    length: usize,
}

impl<T> Default for BlockList<T> {
    fn default() -> Self {
        Self { blocks: Arc::default(), length: 0 }
    }
}

impl<T: Clone> BlockList<T> {
    /// Returns how many items there are.
    pub(crate) const fn length(&self) -> usize {
        self.length
    }

    /// Returns the item at `index`, or `None` past the last one.
    pub(crate) fn get(&self, index: usize) -> Option<&T> {
        let (block, in_block) = place_of(index)?;
        self.blocks.get(block)?.get(in_block)
    }

    /// Returns the item at `index` to change it, or `None` past the last one.
    pub(crate) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        let (block, in_block) = place_of(index)?;
        // Nothing is copied for an item that is not there.
        self.get(index)?;
        Arc::make_mut(Arc::make_mut(&mut self.blocks).get_mut(block)?).get_mut(in_block)
    }

    /// Returns the last item, or `None` in an empty list.
    pub(crate) fn last(&self) -> Option<&T> {
        self.get(self.length.checked_sub(1)?)
    }

    /// Adds `item` at the end.
    pub(crate) fn push(&mut self, item: T) {
        let blocks = Arc::make_mut(&mut self.blocks);
        match blocks.last_mut().filter(|last| last.len() < BLOCK_LENGTH) {
            Some(last) => Arc::make_mut(last).push(item),
            None => blocks.push(Arc::new(vec![item])),
        }
        self.length = self.length.saturating_add(1);
    }

    /// Returns the index of the first item for which `is_before` does not hold, when it holds for all items up to one place in the list and for none behind it.
    pub(crate) fn partition_point(&self, is_before: impl Fn(&T) -> bool) -> usize {
        let begins_before = |block: &Arc<Vec<T>>| block.first().is_some_and(&is_before);
        let Some(block) = self.blocks.partition_point(begins_before).checked_sub(1) else { return 0 };
        let in_block = self.blocks.get(block).map_or(0, |items| items.partition_point(&is_before));
        block.saturating_mul(BLOCK_LENGTH).saturating_add(in_block)
    }

    /// Does the same among the items at `range` only.
    pub(crate) fn partition_point_in(&self, range: Range<usize>, is_before: impl Fn(&T) -> bool) -> usize {
        let Range { mut start, mut end } = range;
        while start < end {
            let middle = start.midpoint(end);
            if self.get(middle).is_some_and(&is_before) {
                start = middle.saturating_add(1);
            } else {
                end = middle;
            }
        }
        start
    }
}

/// Returns the index of the block that the item at `index` is in, and the item's index there.
fn place_of(index: usize) -> Option<(usize, usize)> {
    index.checked_div(BLOCK_LENGTH).zip(index.checked_rem(BLOCK_LENGTH))
}

#[cfg(test)]
#[path = "../tests/unit/block_list.rs"]
mod tests;
