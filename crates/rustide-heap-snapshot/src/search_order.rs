//! The [`SearchOrder`] type.

use crate::{
    HeapRoots, HeapSnapshotError, NumberGroups,
    analysis_progress::WorkMeter,
    memory_room::{filled, room_for},
    numbers::{read, to_number, to_place, write},
};

/// How many references of one object are looked at before the progress is told.
const REFERENCES_AT_ONCE: usize = 1 << 14;

/// The held objects in the order in which a search in depth from the roots comes to them.
///
/// Each gets a **search number** from 1 on. The number 0 stands for what is made up to hold all roots, and for an object that the search did not come to.
#[derive(Debug)]
pub(crate) struct SearchOrder {
    /// The object with each search number. The first entry stands for the roots and means nothing.
    pub(crate) objects: Vec<u32>,
    /// The search number of each object.
    pub(crate) numbers: Vec<u32>,
    /// The search number from which the search came to each search number.
    pub(crate) parents: Vec<u32>,
    /// An array with an entry for each search number that is not needed any more, for another use.
    pub(crate) unused: Vec<u32>,
}

impl SearchOrder {
    /// Searches from `roots` along `references`. It takes the same memory however deep the objects are linked: there is no stack, only the reference at which
    /// the search stands in each object.
    pub(crate) fn search(references: &NumberGroups<'_>, roots: &HeapRoots, meter: &mut WorkMeter<'_>) -> Result<Self, HeapSnapshotError> {
        let count = references.group_count();
        let entry_count = count.saturating_add(1);
        let mut order = Self { objects: room_for(entry_count)?, numbers: filled(0, count)?, parents: room_for(entry_count)?, unused: filled(0, entry_count)? };
        order.objects.push(0);
        order.parents.push(0);
        for root in roots.held_objects() {
            if read(&order.numbers, *root) == 0 {
                let number = order.add(*root, 0);
                order.search_from(number, references, meter)?;
            }
        }
        Ok(order)
    }

    /// Returns how many objects are held.
    pub(crate) const fn held_count(&self) -> usize {
        self.objects.len().saturating_sub(1)
    }

    /// Searches all that can be reached from the object with the search number `first` and was not found yet.
    fn search_from(&mut self, first: u32, references: &NumberGroups<'_>, meter: &mut WorkMeter<'_>) -> Result<(), HeapSnapshotError> {
        let mut present = first;
        while present != 0 {
            let targets = references.members_of(read(&self.objects, present));
            let start = to_place(read(&self.unused, present));
            let end = start.saturating_add(REFERENCES_AT_ONCE).min(targets.len());
            let rest = targets.get(start..end).unwrap_or_default();
            let found = rest.iter().position(|target| read(&self.numbers, *target) == 0);
            let looked_at = found.map_or(rest.len(), |place| place.saturating_add(1));
            meter.advance(looked_at)?;
            write(&mut self.unused, present, to_number(start.saturating_add(looked_at)));
            if let Some(target) = found.and_then(|place| rest.get(place)) {
                present = self.add(*target, present);
            } else if end == targets.len() {
                present = read(&self.parents, present);
            }
        }
        Ok(())
    }

    /// Gives `object` the next search number, which it returns.
    fn add(&mut self, object: u32, parent: u32) -> u32 {
        let number = to_number(self.objects.len());
        self.objects.push(object);
        self.parents.push(parent);
        write(&mut self.numbers, object, number);
        number
    }
}
