//! Finding the objects that only delegates hold (MEMPROF-067).

use crate::{
    AnalysisProgress, DirectDominator, DominatorTree, HeapRoots, HeapSnapshotError, NumberGroups, ObjectNumber, ObjectSet, SnapshotPart,
    memory_room::{filled, push_into},
    numbers::{read, to_number, to_place, write},
};

/// What refers to the objects of a snapshot, and what holds each alone.
#[derive(Debug, Clone, Copy)]
pub struct HeldObjects<'snapshot> {
    /// The dominators.
    pub tree: DominatorTree<'snapshot>,
    /// The objects that refer to each object.
    pub holders: NumberGroups<'snapshot>,
    /// The roots.
    pub roots: &'snapshot HeapRoots,
}

impl HeldObjects<'_> {
    /// Finds the targets of delegates that would be free if the delegates did not point to them. `target_of` says for an object whether it is a delegate, by
    /// `Some`, and to which object it points then, if to any.
    ///
    /// A delegate is never such a target. An object is one when no root holds it and everything else that refers to it is only there because of it: whoever
    /// comes to such an object from a root comes through a delegate that points to it.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::LengthMismatch`] when the holders are of another snapshot, [`HeapSnapshotError::OutOfMemory`] when there is too little
    /// memory, and [`HeapSnapshotError::Canceled`] when `progress` is canceled.
    pub fn held_by_delegates(
        &self,
        target_of: impl Fn(ObjectNumber) -> Option<Option<ObjectNumber>>,
        progress: &AnalysisProgress,
    ) -> Result<ObjectSet<'static>, HeapSnapshotError> {
        let (count, order) = (self.tree.object_count(), self.tree.order());
        if self.holders.group_count() != count {
            return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::References, expected: count, actual: self.holders.group_count() });
        }
        let mut targets = Vec::new();
        let mut meter = progress.begin(order.len().saturating_mul(2))?;
        // Where each object is in the order, in which everything that one holds alone stands right behind it.
        let mut places = filled(u32::MAX, count)?;
        for (place, object) in order.iter().enumerate() {
            write(&mut places, *object, to_number(place));
            if let Some(Some(target)) = target_of(ObjectNumber::new(*object)) {
                push_into(&mut targets, target.get())?;
            }
            meter.advance(1)?;
        }
        targets.sort_unstable();
        targets.dedup();
        let mut found = Vec::new();
        for target in targets {
            let target = ObjectNumber::new(target);
            let holders = self.holders.members_of(target.get());
            meter.advance(holders.len().saturating_add(1))?;
            let is_free = self.tree.direct_dominator(target) != DirectDominator::Unheld && self.roots.roots_of(target).is_empty();
            if !is_free || target_of(target).is_some() {
                continue;
            }
            let start = read(&places, target.get());
            let end = self.tree.ends().get(to_place(start)).copied().unwrap_or(start);
            let is_other = |holder: &u32| {
                let place = read(&places, *holder);
                place != u32::MAX && !(start..end).contains(&place) && target_of(ObjectNumber::new(*holder)).is_none()
            };
            if !holders.iter().any(is_other) {
                push_into(&mut found, target)?;
            }
        }
        meter.finish();
        ObjectSet::of_chosen(count, found.into_iter().map(Ok))
    }
}

#[cfg(test)]
#[path = "../tests/unit/handler_targets.rs"]
mod tests;
