//! The [`Trail`] type.

use std::{collections::BTreeMap, mem};

use crate::{profiler_view::ProfilerView, trail_block::TrailBlock};

/// How many views Back can go through at most.
const MOST_PLACES: usize = 30;

/// The number of a block of a document. None is given twice.
pub(crate) type BlockId = u64;

/// The subjects by which the user has come to the present one, one below the other, and the views that Back and Forward go through (MEMPROF-060).
#[derive(Debug, Default)]
pub(crate) struct Trail {
    /// The blocks of the trail, and those that Back and Forward can still show.
    blocks: BTreeMap<BlockId, TrailBlock>,
    /// The blocks from top to bottom.
    order: Vec<BlockId>,
    /// The present one, which is in the trail, or none while the page of the session is shown (MEMPROF-017).
    present: Option<BlockId>,
    /// The views that were shown, the oldest first.
    places: Vec<TrailPlace>,
    /// Which of them is shown.
    place: usize,
    /// The number that was given last.
    last_id: BlockId,
}

/// A view that was shown, or the page of the session.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TrailPlace {
    /// The trail at that time.
    order: Vec<BlockId>,
    /// The present block and the view of it, or none for the page.
    shown: Option<(BlockId, ProfilerView)>,
}

/// A direction through the views that were shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrailDirection {
    /// To an earlier one.
    Back,
    /// To a later one.
    Forward,
}

impl Trail {
    /// Returns the blocks from top to bottom with their numbers.
    pub(crate) fn shown(&self) -> impl Iterator<Item = (BlockId, &TrailBlock)> {
        self.order.iter().filter_map(|id| Some((*id, self.blocks.get(id)?)))
    }

    /// Returns all blocks, for whoever lets go of what they have.
    pub(crate) fn into_blocks(self) -> impl Iterator<Item = TrailBlock> {
        self.blocks.into_values()
    }

    /// Returns the number of the present block.
    pub(crate) const fn present_id(&self) -> Option<BlockId> {
        self.present
    }

    /// Returns the present block.
    pub(crate) fn present(&self) -> Option<&TrailBlock> {
        self.blocks.get(&self.present?)
    }

    /// Returns the present block to change it.
    pub(crate) fn present_mut(&mut self) -> Option<&mut TrailBlock> {
        self.blocks.get_mut(&self.present?)
    }

    /// Returns the block `id` to change it.
    pub(crate) fn block_mut(&mut self, id: BlockId) -> Option<&mut TrailBlock> {
        self.blocks.get_mut(&id)
    }

    /// Returns all blocks to change them, each with its number and whether it is in the trail.
    pub(crate) fn blocks_mut(&mut self) -> impl Iterator<Item = (BlockId, bool, &mut TrailBlock)> {
        let order = &self.order;
        self.blocks.iter_mut().map(|(id, block)| (*id, order.contains(id), block))
    }

    /// Puts `block` below the block `parent`, in the place of all that were there, or at the top. It is the present one then.
    pub(crate) fn open(&mut self, parent: Option<BlockId>, block: TrailBlock) {
        let kept = parent.and_then(|id| self.order.iter().position(|other| *other == id)).map_or(0, |place| place.saturating_add(1));
        self.order.truncate(kept);
        self.last_id = self.last_id.saturating_add(1);
        self.order.push(self.last_id);
        self.present = Some(self.last_id);
        self.blocks.insert(self.last_id, block);
        self.note_place();
    }

    /// Goes to the block `id` of the trail, and shows `view` or the view that it had.
    ///
    /// # Errors
    ///
    /// Returns that the trail has no such block.
    pub(crate) fn go_to(&mut self, id: BlockId, view: Option<ProfilerView>) -> Result<(), String> {
        let block = self.blocks.get_mut(&id).filter(|_| self.order.contains(&id)).ok_or("The trail has no such block.")?;
        block.view = view.unwrap_or(block.view);
        self.present = Some(id);
        self.note_place();
        Ok(())
    }

    /// Shows the page of the session. The blocks stay.
    pub(crate) fn show_page(&mut self) {
        self.present = None;
        self.note_place();
    }

    /// Returns the block that is meant when `view` is asked for: the present one if it has that, or else the nearest above it, or else the nearest below.
    /// From the page of the session it is the lowest.
    pub(crate) fn with_view(&self, view: ProfilerView) -> Option<BlockId> {
        let below = self.order.iter().position(|id| Some(*id) == self.present).map_or(self.order.len(), |place| place.saturating_add(1));
        let above = self.order.iter().take(below).rev();
        let mut nearest = above.chain(self.order.iter().skip(below));
        nearest.find(|id| self.blocks.get(id).is_some_and(|block| block.subject.views().contains(&view))).copied()
    }

    /// Returns where the view in `direction` is among those that were shown.
    fn next_place(&self, direction: TrailDirection) -> Option<usize> {
        match direction {
            TrailDirection::Back => self.place.checked_sub(1),
            TrailDirection::Forward => self.place.checked_add(1).filter(|place| *place < self.places.len()),
        }
    }

    /// Returns whether there is a view in `direction`.
    pub(crate) fn can_move(&self, direction: TrailDirection) -> bool {
        self.next_place(direction).is_some()
    }

    /// Shows the view in `direction` again, with the trail as it was then. Returns whether there was one.
    pub(crate) fn step(&mut self, direction: TrailDirection) -> bool {
        self.next_place(direction).is_some_and(|place| self.show_place(place))
    }

    /// Shows the view at `place` of those that were shown. Returns whether there is one.
    fn show_place(&mut self, place: usize) -> bool {
        let Some(found) = self.places.get(place).cloned() else { return false };
        self.place = place;
        if let Some((block, view)) = found.shown.and_then(|(id, view)| Some((self.blocks.get_mut(&id)?, view))) {
            block.view = view;
        }
        (self.order, self.present) = (found.order, found.shown.map(|(id, _)| id));
        true
    }

    /// Takes note of the present view, behind which there is no other now. The page is none before anything was opened.
    fn note_place(&mut self) {
        let place = TrailPlace { order: self.order.clone(), shown: self.present.zip(self.present().map(|block| block.view)) };
        if self.places.get(self.place) == Some(&place) || (place.shown.is_none() && self.places.is_empty()) {
            return;
        }
        self.places.truncate(self.place.saturating_add(1));
        if self.places.len() >= MOST_PLACES {
            self.places.remove(0);
        }
        self.places.push(place);
        self.place = self.places.len().saturating_sub(1);
    }

    /// Removes the blocks for which `is_valid` does not hold, with all views of them. When the present one goes, the view before it that is left is shown,
    /// or the page.
    pub(crate) fn retain(&mut self, is_valid: impl Fn(&TrailBlock) -> bool) {
        let gone: Vec<BlockId> = self.blocks.iter().filter(|(_, block)| !is_valid(block)).map(|(id, _)| *id).collect();
        if gone.is_empty() {
            return;
        }
        let (places, shown) = (mem::take(&mut self.places), self.place);
        for (number, mut place) in places.into_iter().enumerate() {
            let end = place.order.iter().position(|id| gone.contains(id)).unwrap_or(place.order.len());
            place.order.truncate(end);
            if place.shown.is_none_or(|(id, _)| place.order.contains(&id)) && self.places.last() != Some(&place) {
                self.places.push(place);
            }
            if number == shown {
                self.place = self.places.len().saturating_sub(1);
            }
        }
        let end = self.order.iter().position(|id| gone.contains(id)).unwrap_or(self.order.len());
        self.order.truncate(end);
        if self.present.is_some_and(|id| !self.order.contains(&id)) && !self.show_place(self.place) {
            self.order.clear();
            self.present = None;
        }
    }

    /// Takes out the blocks that are neither in the trail nor among the views that were shown, for whoever lets go of what they have.
    pub(crate) fn take_unused(&mut self) -> Vec<TrailBlock> {
        let is_used = |id: &BlockId| self.order.contains(id) || self.places.iter().any(|place| place.order.contains(id));
        let unused: Vec<BlockId> = self.blocks.keys().copied().filter(|id| !is_used(id)).collect();
        unused.iter().filter_map(|id| self.blocks.remove(id)).collect()
    }
}

#[cfg(test)]
#[path = "../tests/unit/trail.rs"]
mod tests;
