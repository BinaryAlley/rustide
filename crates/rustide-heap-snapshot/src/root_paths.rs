//! The [`RootPaths`] type.

use crate::{
    AnalysisProgress, HeapRoots, HeapSnapshotError, NumberGroups, ObjectNumber,
    memory_room::{filled, push_into},
    numbers::{read, to_number, to_place, write},
};

/// What stands in the place of the next object of one that is on no path.
const UNREACHED: u32 = u32::MAX;

/// The shortest path to one object from each object that a root holds and that leads to it (MEMPROF-083). Together the paths are a tree that begins at the
/// object. The default has none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RootPaths {
    /// The next object on the way to the object itself, for each object of the snapshot; itself for the object, and [`UNREACHED`] for one that does not lead
    /// to it.
    next: Vec<u32>,
    /// The objects with a root that lead to it, the nearest first.
    held: Vec<u32>,
    /// How many roots are reached through each object, its own included.
    root_counts: Vec<u32>,
}

impl RootPaths {
    /// Finds the paths to `object`. Equally short ones go through the holder with the lowest address, so that the answer is always the same.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled, and [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn find(object: ObjectNumber, holders: &NumberGroups<'_>, roots: &HeapRoots, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        let count = holders.group_count();
        if to_place(object.get()) >= count {
            return Ok(Self::default());
        }
        let mut meter = progress.begin(holders.total_member_count())?;
        let mut paths = Self { next: filled(UNREACHED, count)?, held: Vec::new(), root_counts: filled(0, count)? };
        write(&mut paths.next, object.get(), object.get());
        // All objects that lead to it, in the order of their distance.
        let mut order = vec![object.get()];
        let mut place = 0_usize;
        while let Some(present) = order.get(place).copied() {
            place = place.saturating_add(1);
            if roots.holds(ObjectNumber::new(present)) {
                push_into(&mut paths.held, present)?;
            }
            for holder in holders.members_of(present) {
                meter.advance(1)?;
                if read(&paths.next, *holder) == UNREACHED {
                    write(&mut paths.next, *holder, present);
                    push_into(&mut order, *holder)?;
                }
            }
        }
        for present in order.iter().rev() {
            let own = to_number(roots.roots_of(ObjectNumber::new(*present)).len());
            let through = read(&paths.root_counts, *present).saturating_add(own);
            write(&mut paths.root_counts, *present, through);
            let next = read(&paths.next, *present);
            if next != *present {
                let sum = read(&paths.root_counts, next).saturating_add(through);
                write(&mut paths.root_counts, next, sum);
            }
        }
        meter.finish();
        Ok(paths)
    }

    /// Returns how many objects with a root lead to the object, which is how many paths there are.
    pub const fn path_count(&self) -> usize {
        self.held.len()
    }

    /// Returns the path at `place`, of which the shortest is the first: from the object itself up to one that a root holds.
    pub fn path(&self, place: usize) -> Option<Vec<ObjectNumber>> {
        let mut present = *self.held.get(place)?;
        let mut path = vec![ObjectNumber::new(present)];
        // The objects lead to each other in the order in which they were found, so that this comes to its end.
        while path.len() <= self.next.len() {
            let next = read(&self.next, present);
            if next == present {
                break;
            }
            path.push(ObjectNumber::new(next));
            present = next;
        }
        path.reverse();
        Some(path)
    }

    /// Returns how many roots are reached through `object`.
    pub fn root_count(&self, object: ObjectNumber) -> u32 {
        read(&self.root_counts, object.get())
    }

    /// Returns those of `holders`, the objects that refer to `object`, whose path goes through it and leads to a root.
    pub fn branches<'groups>(&'groups self, object: ObjectNumber, holders: &NumberGroups<'groups>) -> impl Iterator<Item = ObjectNumber> + 'groups {
        let goes_through = move |holder: &u32| *holder != object.get() && read(&self.next, *holder) == object.get() && read(&self.root_counts, *holder) > 0;
        holders.members_of(object.get()).iter().copied().filter(goes_through).map(ObjectNumber::new)
    }
}

#[cfg(test)]
#[path = "../tests/unit/root_paths.rs"]
mod tests;
