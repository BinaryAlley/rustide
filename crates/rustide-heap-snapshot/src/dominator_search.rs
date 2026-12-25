//! The [`DominatorSearch`] type.

use std::mem;

use crate::{
    HeapRoots, HeapSnapshotError, NumberGroups, ObjectNumber,
    analysis_progress::WorkMeter,
    memory_room::{collected, filled},
    numbers::{read, to_number, write},
    search_order::SearchOrder,
};

/// Works out the direct dominator of each held object with the simple form of the algorithm of Lengauer and Tarjan (MEMPROF-122).
///
/// Everything in it is by search number. The objects are gone through from the last one that the search found to the first; those that were gone through are
/// **linked** to the ones that the search came from. The names of the algorithm are kept: the **semidominator** of an object is a first guess at its dominator,
/// and its **label** is the one with the smallest semidominator on the way up through what is linked, which gets shorter each time it is walked.
#[derive(Debug)]
pub(crate) struct DominatorSearch {
    /// For what is not linked, the one that the search came from; for what is linked, one further up.
    ancestors: Vec<u32>,
    /// The semidominator of each, and at first itself.
    semidominators: Vec<u32>,
    /// The label of each, and at first itself.
    labels: Vec<u32>,
    /// The direct dominators. While an object waits in a bucket, the next one in it.
    dominators: Vec<u32>,
    /// The first of the objects that wait for each, because it is their semidominator; 0 for none.
    buckets: Vec<u32>,
}

impl DominatorSearch {
    /// Returns the search number of the direct dominator of each search number, in which 0 stands for the roots. The numbers of `order` that are not needed
    /// behind it are freed.
    pub(crate) fn search(
        order: &mut SearchOrder,
        holders: &NumberGroups<'_>,
        roots: &HeapRoots,
        meter: &mut WorkMeter<'_>,
    ) -> Result<Vec<u32>, HeapSnapshotError> {
        let count = order.objects.len();
        let entry_count = to_number(count);
        let mut dominators = mem::take(&mut order.unused);
        dominators.truncate(count);
        dominators.fill(0);
        let mut search = Self {
            ancestors: mem::take(&mut order.parents),
            semidominators: collected(0..entry_count, count)?,
            labels: collected(0..entry_count, count)?,
            dominators,
            buckets: filled(0, count)?,
        };
        let numbers = mem::take(&mut order.numbers);
        for present in (1..entry_count).rev() {
            search.empty_bucket(present);
            let object = read(&order.objects, present);
            let semidominator =
                if roots.holds(ObjectNumber::new(object)) { 0 } else { search.semidominator(present, (holders.members_of(object), &numbers), meter)? };
            write(&mut search.semidominators, present, semidominator);
            if semidominator == read(&search.ancestors, present) {
                write(&mut search.dominators, present, semidominator);
            } else {
                let next = read(&search.buckets, semidominator);
                write(&mut search.dominators, present, next);
                write(&mut search.buckets, semidominator, present);
            }
            meter.advance(1)?;
        }
        drop(numbers);
        search.finish(entry_count, meter)
    }

    /// Returns the smallest semidominator that a holder of `present` gives. `holders` are its holders with the search number of each object.
    fn semidominator(&mut self, present: u32, (holders, numbers): (&[u32], &[u32]), meter: &mut WorkMeter<'_>) -> Result<u32, HeapSnapshotError> {
        let mut smallest = read(&self.ancestors, present);
        for holder in holders {
            let number = read(numbers, *holder);
            if number != 0 {
                let label = self.label(number, present);
                smallest = smallest.min(read(&self.semidominators, label));
            }
            meter.advance(1)?;
        }
        Ok(smallest)
    }

    /// Works out the dominators of the objects that have waited for `present`, or where to look them up at the end.
    fn empty_bucket(&mut self, present: u32) {
        let mut waiting = read(&self.buckets, present);
        while waiting != 0 {
            let next = read(&self.dominators, waiting);
            let label = self.label(waiting, present);
            let is_lower = read(&self.semidominators, label) < read(&self.semidominators, waiting);
            write(&mut self.dominators, waiting, if is_lower { label } else { present });
            waiting = next;
        }
    }

    /// Returns the label of `number`, where all numbers above `present` are linked. The way that is walked for it is shortened: afterwards everything on it is
    /// linked right below its end.
    ///
    /// It needs no stack for that: on the way up each entry is turned to point back down.
    fn label(&mut self, number: u32, present: u32) -> u32 {
        if number <= present {
            return number;
        }
        let (mut below, mut node) = (0, number);
        let mut above = read(&self.ancestors, node);
        while above > present {
            write(&mut self.ancestors, node, below);
            (below, node) = (node, above);
            above = read(&self.ancestors, node);
        }
        let end = above;
        let mut best = read(&self.labels, node);
        while below != 0 {
            let next = read(&self.ancestors, below);
            let own = read(&self.labels, below);
            if read(&self.semidominators, best) < read(&self.semidominators, own) {
                write(&mut self.labels, below, best);
            } else {
                best = own;
            }
            write(&mut self.ancestors, below, end);
            below = next;
        }
        best
    }

    /// Returns the dominators when every object was gone through.
    fn finish(self, entry_count: u32, meter: &mut WorkMeter<'_>) -> Result<Vec<u32>, HeapSnapshotError> {
        let Self { ancestors, semidominators, labels, mut dominators, buckets } = self;
        drop((ancestors, labels));
        let mut waiting = read(&buckets, 0);
        while waiting != 0 {
            let next = read(&dominators, waiting);
            write(&mut dominators, waiting, 0);
            waiting = next;
        }
        drop(buckets);
        for number in 1..entry_count {
            let dominator = read(&dominators, number);
            if dominator != read(&semidominators, number) {
                let further = read(&dominators, dominator);
                write(&mut dominators, number, further);
            }
            meter.advance(1)?;
        }
        Ok(dominators)
    }
}
