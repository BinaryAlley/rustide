//! The [`WaySearch`] type.

use std::{cmp::Reverse, collections::BinaryHeap};

use crate::{
    DirectDominator, DominatorTree, HeapSnapshotError, NumberGroups, ObjectNumber, RootDistances,
    analysis_progress::WorkMeter,
    memory_room::filled,
    numbers::{read, write},
    object_bits::ObjectBits,
};

/// Finds one way after the other from an object up to a root (MEMPROF-057).
///
/// A way has no object of those before it, except for the ones that every path to the object goes through, and it begins with another object than they do.
///
/// It goes backwards along the references and always on from the object over which the shortest way could lead, for which the known distances from the roots
/// are a lower limit. So it mostly looks at few objects more than the way has.
#[derive(Debug)]
pub(crate) struct WaySearch<'search> {
    /// The object.
    start: ObjectNumber,
    /// The references backwards.
    holders: &'search NumberGroups<'search>,
    /// The dominators.
    tree: &'search DominatorTree<'search>,
    /// The distances from the roots.
    distances: &'search RootDistances<'search>,
    /// The objects that every path goes through.
    shared_by_all: ObjectBits,
    /// The object, and those of the ways that were found which are not on every path.
    used: Vec<ObjectNumber>,
    /// Whether a way has begun with the direct dominator of the object.
    has_begun_with_dominator: bool,
}

impl<'search> WaySearch<'search> {
    /// Creates the search from `start`, which something holds.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub(crate) fn new(
        start: ObjectNumber,
        holders: &'search NumberGroups<'search>,
        tree: &'search DominatorTree<'search>,
        distances: &'search RootDistances<'search>,
    ) -> Result<Self, HeapSnapshotError> {
        let mut shared_by_all = ObjectBits::new(holders.group_count())?;
        let mut present = start;
        while let DirectDominator::Object(dominator) = tree.direct_dominator(present) {
            shared_by_all.insert(dominator.get());
            present = dominator;
        }
        Ok(Self { start, holders, tree, distances, shared_by_all, used: vec![start], has_begun_with_dominator: false })
    }

    /// Returns the objects of the shortest way that is left, without the one where the search starts, or `None` when there is none.
    pub(crate) fn next_way(&mut self, meter: &mut WorkMeter<'_>) -> Result<Option<Vec<ObjectNumber>>, HeapSnapshotError> {
        let mut blocked = BlockedObjects::new(self.holders.group_count())?;
        self.used.iter().for_each(|object| blocked.block(*object));
        // For each object how many steps the shortest way to it has; 0 for one that was not reached.
        let mut steps = filled(0_u32, self.holders.group_count())?;
        let mut waiting = BinaryHeap::from([Reverse((0_u32, self.start.get()))]);
        let mut passed = ObjectBits::new(self.holders.group_count())?;
        let mut shortest = None;
        while let Some(Reverse((length, object))) = waiting.pop() {
            if shortest.is_some_and(|shortest| length > shortest) {
                break;
            }
            if !passed.insert(object) {
                continue;
            }
            let step = read(&steps, object);
            if step != 0 && step == length {
                shortest = Some(length);
                continue;
            }
            for holder in self.holders.members_of(object) {
                meter.advance(1)?;
                let holder = ObjectNumber::new(*holder);
                let (known, next) = (read(&steps, holder.get()), step.saturating_add(1));
                let Some(distance) = self.distances.distance_of(holder).filter(|_| known == 0 || next < known) else { continue };
                if self.can_step(object, holder) && !blocked.is_cut_off(holder, self.tree) {
                    write(&mut steps, holder.get(), next);
                    waiting.push(Reverse((next.saturating_add(distance), holder.get())));
                }
            }
        }
        let Some(shortest) = shortest else { return Ok(None) };
        let way = self.first_way_of_length(shortest, &steps, meter)?;
        if way.is_empty() {
            return Ok(None);
        }
        self.has_begun_with_dominator |= way.first().is_some_and(|first| self.shared_by_all.contains(first.get()));
        self.used.extend(way.iter().copied().filter(|object| !self.shared_by_all.contains(object.get())));
        Ok(Some(way))
    }

    /// Returns whether a way can go from `object` to `holder`, as far as ways before it have not begun in the same manner.
    fn can_step(&self, object: u32, holder: ObjectNumber) -> bool {
        object != self.start.get() || !self.has_begun_with_dominator || !self.shared_by_all.contains(holder.get())
    }

    /// Returns the way with `length` objects that has the lower address where it first differs from another. `steps` are exact for every object on such a way.
    /// It is empty when the distances from the roots are not those of this snapshot.
    fn first_way_of_length(&self, length: u32, steps: &[u32], meter: &mut WorkMeter<'_>) -> Result<Vec<ObjectNumber>, HeapSnapshotError> {
        let mut passed = ObjectBits::new(steps.len())?;
        let mut way: Vec<ObjectNumber> = Vec::new();
        // The holders of the object where the way starts, and of each object on it, that were not tried yet.
        let mut untried = vec![self.holders.members_of(self.start.get()).iter()];
        while let Some(holders) = untried.last_mut() {
            let step = u32::try_from(way.len()).unwrap_or(u32::MAX).saturating_add(1);
            let present = way.last().copied().unwrap_or(self.start).get();
            let Some(holder) = holders.next().copied().map(ObjectNumber::new) else {
                untried.pop();
                way.pop();
                continue;
            };
            meter.advance(1)?;
            let distance = self.distances.distance_of(holder);
            let is_on_time = read(steps, holder.get()) == step && distance.is_some_and(|distance| step.saturating_add(distance) <= length);
            if !is_on_time || !self.can_step(present, holder) || !passed.insert(holder.get()) {
                continue;
            }
            way.push(holder);
            if step == length {
                return Ok(way);
            }
            untried.push(self.holders.members_of(holder.get()).iter());
        }
        Ok(way)
    }
}

/// Which objects have no path to a root any more when some are blocked, because one of these dominates them.
///
/// It goes up through the dominators and takes note of what it finds, so that it goes through each object only once.
#[derive(Debug)]
pub(crate) struct BlockedObjects {
    /// The blocked objects and those known to be dominated by one.
    cut_off: ObjectBits,
    /// The objects known not to be.
    free: ObjectBits,
}

impl BlockedObjects {
    /// Creates an empty set for a snapshot with `object_count` objects.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub(crate) fn new(object_count: usize) -> Result<Self, HeapSnapshotError> {
        Ok(Self { cut_off: ObjectBits::new(object_count)?, free: ObjectBits::new(object_count)? })
    }

    /// Blocks `object`. It must not have been found free before.
    pub(crate) fn block(&mut self, object: ObjectNumber) {
        self.cut_off.insert(object.get());
    }

    /// Returns whether every path to `object` goes through a blocked one, or none leads to it at all.
    pub(crate) fn is_cut_off(&mut self, object: ObjectNumber, tree: &DominatorTree<'_>) -> bool {
        let mut top = object;
        let is_cut_off = loop {
            if self.cut_off.contains(top.get()) {
                break true;
            }
            if self.free.contains(top.get()) {
                break false;
            }
            match tree.direct_dominator(top) {
                DirectDominator::Object(dominator) => top = dominator,
                DirectDominator::Roots => break false,
                DirectDominator::Unheld => break true,
            }
        };
        let found = if is_cut_off { &mut self.cut_off } else { &mut self.free };
        let mut present = object;
        while found.insert(present.get()) {
            let DirectDominator::Object(dominator) = tree.direct_dominator(present) else { break };
            present = dominator;
        }
        is_cut_off
    }
}
