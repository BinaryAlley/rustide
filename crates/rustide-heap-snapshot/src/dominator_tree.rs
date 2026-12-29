//! The [`DominatorTree`] type.

use crate::{
    AnalysisProgress, HeapObjects, HeapRoots, HeapSnapshotError, NumberArray, NumberGroups, ObjectNumber, ObjectSet, ObjectSizes, RootKind, SnapshotPart,
    TypeNumber, TypeTotal,
    analysis_progress::WorkMeter,
    dominator_search::DominatorSearch,
    memory_room::{collected, filled, push_into},
    numbers::{read, to_count, to_number, to_place, write},
    object_bits::ObjectBits,
    search_order::SearchOrder,
};

/// What stands in the place of the direct dominator of an object that nothing holds. The number of objects stands for the roots.
const UNHELD: u32 = u32::MAX;

/// The most bytes for each object that [`DominatorTreeBuffer::work_out`] has in use at one time.
const BYTES_FOR_EACH_OBJECT: u64 = 32;

/// Which object holds each object alone, and how much would be freed with each (MEMPROF-122).
///
/// The objects are also in an **order** in which everything that one retains stands right behind it, so that it is a range (MEMPROF-121).
#[derive(Debug, Clone, Copy)]
pub struct DominatorTree<'snapshot> {
    /// The direct dominator of each object, the number of objects for one that no single object holds, or [`UNHELD`].
    dominators: &'snapshot [u32],
    /// The held objects in the order of the tree.
    order: &'snapshot [u32],
    /// For each place in the order, where what its object retains ends.
    ends: &'snapshot [u32],
    /// The retained size of each object.
    retained_sizes: &'snapshot [u64],
}

impl<'snapshot> DominatorTree<'snapshot> {
    /// Creates the tree from the arrays of a [`DominatorTreeBuffer`] that have been outside of this crate since, such as in a file.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when they do not fit together, so that the tree would have a circle or lack an object.
    pub fn new(
        dominators: &'snapshot [u32],
        order: &'snapshot [u32],
        ends: &'snapshot [u32],
        retained_sizes: &'snapshot [u64],
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        let count = dominators.len();
        check_length(SnapshotPart::Dominators, order.len(), ends.len())?;
        check_length(SnapshotPart::RetainedSizes, count, retained_sizes.len())?;
        let mut meter = progress.begin(order.len().saturating_add(count))?;
        let tree = Self { dominators, order, ends, retained_sizes };
        tree.check_order(&mut meter)?;
        let mut held_count = 0_usize;
        for dominator in dominators {
            held_count = held_count.saturating_add(usize::from(*dominator != UNHELD));
            meter.advance(1)?;
        }
        if held_count != order.len() {
            return Err(HeapSnapshotError::Contradiction { part: SnapshotPart::Dominators, place: order.len() });
        }
        meter.finish();
        Ok(tree)
    }

    /// Returns how many objects are held, directly or not, by a root.
    pub const fn held_count(&self) -> usize {
        self.order.len()
    }

    /// Returns how many objects the snapshot has.
    pub(crate) const fn object_count(&self) -> usize {
        self.dominators.len()
    }

    /// Returns the held objects in the order of the tree.
    pub(crate) const fn order(&self) -> &'snapshot [u32] {
        self.order
    }

    /// Returns for each place in the order where what its object retains ends.
    pub(crate) const fn ends(&self) -> &'snapshot [u32] {
        self.ends
    }

    /// Returns what holds `object` alone.
    #[inline]
    pub fn direct_dominator(&self, object: ObjectNumber) -> DirectDominator {
        match self.dominators.get(to_place(object.get())) {
            Some(dominator) if to_place(*dominator) < self.dominators.len() => DirectDominator::Object(ObjectNumber::new(*dominator)),
            Some(dominator) if *dominator != UNHELD => DirectDominator::Roots,
            Some(_) | None => DirectDominator::Unheld,
        }
    }

    /// Returns the retained size of `object` in bytes: its own and that of everything that it dominates; 0 when nothing holds it.
    #[inline]
    pub fn retained_size(&self, object: ObjectNumber) -> u64 {
        self.retained_sizes.get(to_place(object.get())).copied().unwrap_or(0)
    }

    /// Returns `object` and everything that would be freed with it, as a range for [`ObjectSet::from_range`]; nothing when nothing holds it (MEMPROF-063).
    ///
    /// It looks through all held objects for the place of this one, which takes some milliseconds for 10 million.
    pub fn retained_objects(&self, object: ObjectNumber) -> &'snapshot [u32] {
        let place = self.order.iter().position(|other| *other == object.get());
        let range = place.and_then(|start| self.order.get(start..to_place(*self.ends.get(start)?)));
        range.unwrap_or_default()
    }

    /// Returns the retained size of each type by its number: the sum over those of its objects that no other object of the type dominates (MEMPROF-051).
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `objects` are those of another snapshot, there is too little memory, or `progress` is canceled.
    pub fn retained_by_type(&self, objects: &HeapObjects<'_>, progress: &AnalysisProgress) -> Result<Vec<u64>, HeapSnapshotError> {
        self.retained_by_group(objects, |object| objects.type_of(object).map(TypeNumber::get), objects.type_count(), progress)
    }

    /// Returns the retained size of each of `group_count` groups: the sum over those of its objects that no other object of the group dominates (MEMPROF-061,
    /// MEMPROF-064). `groups_of` gives the groups that an object is in.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `objects` are those of another snapshot, there is too little memory, or `progress` is canceled.
    pub fn retained_by_group<Groups: IntoIterator<Item = u32>>(
        &self,
        objects: &HeapObjects<'_>,
        groups_of: impl Fn(ObjectNumber) -> Groups,
        group_count: usize,
        progress: &AnalysisProgress,
    ) -> Result<Vec<u64>, HeapSnapshotError> {
        check_length(SnapshotPart::Dominators, objects.object_count(), self.dominators.len())?;
        let mut meter = progress.begin(self.order.len())?;
        // For each group its sum, and where that ends which was retained by the last object that counted.
        let mut groups = filled((0_u64, 0_u32), group_count)?;
        for ((place, object), end) in (0_u32..).zip(self.order).zip(self.ends) {
            let object = ObjectNumber::new(*object);
            for group in groups_of(object) {
                if let Some((sum, counted_end)) = groups.get_mut(to_place(group))
                    && place >= *counted_end
                {
                    *sum = sum.saturating_add(self.retained_size(object));
                    *counted_end = *end;
                }
            }
            meter.advance(1)?;
        }
        meter.finish();
        let count = groups.len();
        collected(groups.into_iter().map(|(sum, _)| sum), count)
    }

    /// Returns for each type how many of its objects no other object holds alone, and what these retain (MEMPROF-066). Together that is everything that is
    /// held.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `objects` are those of another snapshot, there is too little memory, or `progress` is canceled.
    pub fn outermost_by_type(&self, objects: &HeapObjects<'_>, progress: &AnalysisProgress) -> Result<Vec<TypeTotal>, HeapSnapshotError> {
        check_length(SnapshotPart::Dominators, objects.object_count(), self.dominators.len())?;
        let mut meter = progress.begin(self.order.len())?;
        let mut totals = filled(TypeTotal::default(), objects.type_count())?;
        let mut place = 0_usize;
        while let Some((object, end)) = self.order.get(place).zip(self.ends.get(place)) {
            let object = ObjectNumber::new(*object);
            if let Some(total) = objects.type_of(object).and_then(|number| totals.get_mut(to_place(number.get()))) {
                total.object_count = total.object_count.saturating_add(1);
                total.bytes = total.bytes.saturating_add(self.retained_size(object));
            }
            let next = to_place(*end).max(place.saturating_add(1));
            meter.advance(next.saturating_sub(place))?;
            place = next;
        }
        meter.finish();
        Ok(totals)
    }

    /// Returns the objects that only roots of the kind `kind` hold, directly or not (MEMPROF-067).
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `references` or `roots` are those of another snapshot, there is too little memory, or `progress` is canceled.
    pub fn held_only_by(
        &self,
        kind: RootKind,
        references: &NumberGroups<'_>,
        roots: &HeapRoots,
        progress: &AnalysisProgress,
    ) -> Result<ObjectSet<'static>, HeapSnapshotError> {
        let count = self.dominators.len();
        check_length(SnapshotPart::References, count, references.group_count())?;
        check_length(SnapshotPart::Roots, count, roots.object_count())?;
        if !roots.has_kind(kind) {
            return Ok(ObjectSet::default());
        }
        let mut meter = progress.begin(references.total_member_count().saturating_add(self.order.len()))?;
        let held = self.not_reached(roots.held_by_others_than(kind), ObjectBits::new(count)?, references, &mut meter)?;
        meter.finish();
        ObjectSet::from_bits(held)
    }

    /// Returns everything that would be freed with all objects of `set` together, them included (MEMPROF-063). That can be more than what each retains, as
    /// several can hold something only together.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `references` or `roots` are those of another snapshot, there is too little memory, or `progress` is canceled.
    pub fn retained_by_set(
        &self,
        set: &ObjectSet<'_>,
        references: &NumberGroups<'_>,
        roots: &HeapRoots,
        progress: &AnalysisProgress,
    ) -> Result<ObjectSet<'static>, HeapSnapshotError> {
        let count = self.dominators.len();
        check_length(SnapshotPart::References, count, references.group_count())?;
        check_length(SnapshotPart::Roots, count, roots.object_count())?;
        let mut meter = progress.begin(references.total_member_count().saturating_add(set.object_count()).saturating_add(self.order.len()))?;
        // The objects of the set, and then also those that are still held without them.
        let mut passed = ObjectBits::new(count)?;
        let mut retained = ObjectBits::new(count)?;
        for object in set.objects() {
            passed.insert(object.get());
            if self.direct_dominator(object) != DirectDominator::Unheld {
                retained.insert(object.get());
            }
            meter.advance(1)?;
        }
        let freed = self.not_reached(roots.held_objects().iter().copied(), passed, references, &mut meter)?;
        for object in freed.numbers() {
            retained.insert(object);
        }
        meter.finish();
        ObjectSet::from_bits(retained)
    }

    /// Returns the held objects that `references` do not lead to from `starts`, when nobody goes through those that are `passed` already.
    fn not_reached(
        &self,
        starts: impl Iterator<Item = u32>,
        mut passed: ObjectBits,
        references: &NumberGroups<'_>,
        meter: &mut WorkMeter<'_>,
    ) -> Result<ObjectBits, HeapSnapshotError> {
        let mut waiting = Vec::new();
        for object in starts {
            if passed.insert(object) {
                push_into(&mut waiting, object)?;
            }
        }
        while let Some(object) = waiting.pop() {
            for target in references.members_of(object) {
                if passed.insert(*target) {
                    push_into(&mut waiting, *target)?;
                }
                meter.advance(1)?;
            }
        }
        let mut left = ObjectBits::new(self.dominators.len())?;
        for object in self.order {
            if !passed.contains(*object) {
                left.insert(*object);
            }
            meter.advance(1)?;
        }
        Ok(left)
    }

    /// Checks that the order has each object at most once, and that the ranges of what they retain lie in each other as the dominators say.
    fn check_order(&self, meter: &mut WorkMeter<'_>) -> Result<(), HeapSnapshotError> {
        let (part, count) = (SnapshotPart::Dominators, self.dominators.len());
        let mut seen = ObjectBits::new(count)?;
        // The ranges around the present place, from the outermost to the innermost: the object and the end of each.
        let mut around: Vec<(u32, u32)> = Vec::new();
        let outermost = (to_number(count), to_number(self.order.len()));
        for ((place, object), end) in self.order.iter().enumerate().zip(self.ends) {
            if to_place(*object) >= count {
                return Err(HeapSnapshotError::OutOfRange { part, place, number: *object, count });
            }
            while around.pop_if(|(_, inner_end)| to_place(*inner_end) <= place).is_some() {}
            let (dominator, limit) = around.last().copied().unwrap_or(outermost);
            let is_in_range = to_place(*end) > place && *end <= limit;
            if !is_in_range || !seen.insert(*object) || read(self.dominators, *object) != dominator {
                return Err(HeapSnapshotError::Contradiction { part, place });
            }
            push_into(&mut around, (*object, *end))?;
            meter.advance(1)?;
        }
        Ok(())
    }
}

/// What holds an object alone, so that the object would be freed with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DirectDominator {
    /// The nearest object that every path to it goes through.
    Object(ObjectNumber),
    /// No single object does: a root holds it, or several objects that have nothing in common.
    Roots,
    /// Nothing holds it at all.
    Unheld,
}

/// The arrays of a [`DominatorTree`] as they were worked out, to be written to a file or used from memory. The default has no objects.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DominatorTreeBuffer {
    /// The direct dominator of each object. The number of objects stands for the roots, and the largest number for an object that nothing holds.
    pub dominators: NumberArray<u32>,
    /// The held objects in the order of the tree.
    pub order: NumberArray<u32>,
    /// For each place in the order, where what its object retains ends.
    pub ends: NumberArray<u32>,
    /// The retained size of each object in bytes.
    pub retained_sizes: NumberArray<u64>,
}

impl DominatorTreeBuffer {
    /// Returns how many bytes [`DominatorTreeBuffer::work_out`] needs at most for `object_count` objects, the result included and the arrays that it is given
    /// not. That does not depend on how the objects refer to each other (MEMPROF-125).
    pub fn required_memory(object_count: usize) -> u64 {
        to_count(object_count).saturating_add(1).saturating_mul(BYTES_FOR_EACH_OBJECT)
    }

    /// Works out the tree from the references of each object, the same backwards, the roots and the sizes.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when these belong to different numbers of objects, there is too little memory, or `progress` is canceled.
    pub fn work_out(
        references: &NumberGroups<'_>,
        holders: &NumberGroups<'_>,
        roots: &HeapRoots,
        sizes: &ObjectSizes<'_>,
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        let count = references.group_count();
        check_length(SnapshotPart::References, count, holders.group_count())?;
        check_length(SnapshotPart::Roots, count, roots.object_count())?;
        check_length(SnapshotPart::Sizes, count, sizes.object_count())?;
        // Each reference is followed forwards and backwards, and each object is gone through once in the search, once for its dominator and twice for the tree.
        let mut meter = progress.begin(references.total_member_count().saturating_add(count.saturating_mul(2)).saturating_mul(2))?;
        let mut order = SearchOrder::search(references, roots, &mut meter)?;
        let dominators = DominatorSearch::search(&mut order, holders, roots, &mut meter)?;
        let buffer = Self::arrange(&order, &dominators, sizes, &mut meter)?;
        meter.finish();
        Ok(buffer)
    }

    /// Returns the tree. Arrays that were worked out by this crate fit together; others are checked by [`DominatorTree::new`].
    pub fn as_tree(&self) -> DominatorTree<'_> {
        DominatorTree { dominators: &self.dominators, order: &self.order, ends: &self.ends, retained_sizes: &self.retained_sizes }
    }

    /// Puts the objects in the order of the tree and sums up their sizes. `dominators` are search numbers, each smaller than that of what it dominates.
    fn arrange(search: &SearchOrder, dominators: &[u32], sizes: &ObjectSizes<'_>, meter: &mut WorkMeter<'_>) -> Result<Self, HeapSnapshotError> {
        let (count, held_count) = (sizes.object_count(), search.held_count());
        let last = to_number(held_count);
        let (mut dominator_entries, mut order, mut ends) = (filled(UNHELD, count)?, filled(0, held_count)?, filled(0, held_count)?);
        let mut retained_sizes = filled(0, count)?;
        // First how many objects each retains, itself included.
        let mut places = filled(1_u32, held_count.saturating_add(1))?;
        for number in (1..=last).rev() {
            let (object, dominator) = (read(&search.objects, number), read(dominators, number));
            let retained_count = read(&places, number).saturating_add(read(&places, dominator));
            write(&mut places, dominator, retained_count);
            let size = add_size(&mut retained_sizes, object, sizes.size_of(ObjectNumber::new(object)));
            let holder = if dominator == 0 { to_number(count) } else { read(&search.objects, dominator) };
            write(&mut dominator_entries, object, holder);
            if dominator != 0 {
                add_size(&mut retained_sizes, holder, size);
            }
            meter.advance(1)?;
        }
        // Then, for those that have their place, where the next object below them goes. Until its turn comes, the entry of an object is still its count.
        write(&mut places, 0, 0);
        for number in 1..=last {
            let dominator = read(dominators, number);
            let place = read(&places, dominator);
            let end = place.saturating_add(read(&places, number));
            write(&mut places, dominator, end);
            write(&mut places, number, place.saturating_add(1));
            write(&mut order, place, read(&search.objects, number));
            write(&mut ends, place, end);
            meter.advance(1)?;
        }
        Ok(Self { dominators: dominator_entries.into(), order: order.into(), ends: ends.into(), retained_sizes: retained_sizes.into() })
    }
}

/// Adds `size` to the one of `object` in `retained_sizes`, which it returns.
fn add_size(retained_sizes: &mut [u64], object: u32, size: u64) -> u64 {
    let Some(sum) = retained_sizes.get_mut(to_place(object)) else { return 0 };
    *sum = sum.saturating_add(size);
    *sum
}

/// Checks that a part of a snapshot is as long as those that it belongs to.
fn check_length(part: SnapshotPart, expected: usize, actual: usize) -> Result<(), HeapSnapshotError> {
    if actual == expected { Ok(()) } else { Err(HeapSnapshotError::LengthMismatch { part, expected, actual }) }
}

#[cfg(test)]
#[path = "../tests/unit/dominator_tree.rs"]
mod tests;
