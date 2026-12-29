//! The [`DominatorBranches`], [`DominatorBranch`] and [`BranchWeights`] types.

use std::collections::HashMap;

use crate::{
    AnalysisProgress, DominatorTree, HeapObjects, HeapRoots, HeapSnapshotError, ObjectNumber, ObjectSet, SnapshotPart, TypeNumber, TypeTotal,
    memory_room::{push_into, room_for},
    numbers::{read, to_count, to_number, to_place},
};

/// The dominators of a heap with the objects of one type below the same parent put together (MEMPROF-070), and counted by the objects of a set (MEMPROF-074).
#[derive(Debug, Clone, Copy)]
pub struct DominatorBranches<'snapshot> {
    /// The dominators.
    tree: DominatorTree<'snapshot>,
    /// The objects.
    objects: HeapObjects<'snapshot>,
    /// What counts.
    weights: &'snapshot BranchWeights,
}

/// Objects of one type that the same parent holds alone, with everything that would be freed with them. None of them holds another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DominatorBranch {
    /// Their type.
    kind: TypeNumber,
    /// Their places in the order of the tree, rising.
    places: Vec<u32>,
    /// How many objects would be freed, themselves included, and how large these are; for a set only the objects of the set count.
    total: TypeTotal,
    /// Whether anything that counts is below them.
    has_branches: bool,
}

/// Which objects count in the branches of the dominators. The default is all of them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BranchWeights {
    /// The sums for a set, or `None` for all objects.
    sums: Option<PlaceSums>,
}

/// For each place in the order of the tree, and for the end behind the last one, how many objects of a set come before it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PlaceSums {
    /// How many.
    counts: Vec<u32>,
    /// How many bytes they have.
    bytes: Vec<u64>,
}

impl BranchWeights {
    /// Works out the weights with which only the objects of `set` count.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `objects` are those of another snapshot, there is too little memory, or `progress` is canceled.
    pub fn of_set(tree: &DominatorTree<'_>, objects: &HeapObjects<'_>, set: &ObjectSet<'_>, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        check_objects(tree, objects)?;
        let mut meter = progress.begin(tree.held_count())?;
        let marks = set.as_bits(objects.object_count())?;
        let length = tree.held_count().saturating_add(1);
        let mut sums = PlaceSums { counts: room_for(length)?, bytes: room_for(length)? };
        let (mut count, mut bytes) = (0_u32, 0_u64);
        sums.counts.push(count);
        sums.bytes.push(bytes);
        for object in tree.order() {
            if marks.contains(*object) {
                count = count.saturating_add(1);
                bytes = bytes.saturating_add(objects.size_of(ObjectNumber::new(*object)));
            }
            sums.counts.push(count);
            sums.bytes.push(bytes);
            meter.advance(1)?;
        }
        meter.finish();
        Ok(Self { sums: Some(sums) })
    }
}

impl<'snapshot> DominatorBranches<'snapshot> {
    /// Creates the branches of `tree`, in which the objects count that `weights` say.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::LengthMismatch`] when these belong to different snapshots.
    pub fn new(tree: DominatorTree<'snapshot>, objects: HeapObjects<'snapshot>, weights: &'snapshot BranchWeights) -> Result<Self, HeapSnapshotError> {
        check_objects(&tree, &objects)?;
        let expected = tree.held_count().saturating_add(1);
        if let Some(actual) = weights.sums.as_ref().map(|sums| sums.counts.len()).filter(|length| *length != expected) {
            return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Dominators, expected, actual });
        }
        Ok(Self { tree, objects, weights })
    }

    /// Returns how many of all objects that anything holds count, and how large they are.
    pub fn total(&self) -> TypeTotal {
        match &self.weights.sums {
            Some(sums) => TypeTotal { object_count: sums.counts.last().copied().map_or(0, u64::from), bytes: sums.bytes.last().copied().unwrap_or_default() },
            None => {
                let bytes = self.outermost_places().map(|(place, _)| self.weight(place, None).bytes).fold(0, u64::saturating_add);
                TypeTotal { object_count: to_count(self.tree.held_count()), bytes }
            }
        }
    }

    /// Returns the branches that no single object holds, the largest first.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn outermost(&self, progress: &AnalysisProgress) -> Result<Vec<DominatorBranch>, HeapSnapshotError> {
        self.grouped([(0, self.tree.held_count())].into_iter(), self.tree.held_count(), progress)
    }

    /// Returns the branches directly below `branch`, the largest first.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn below(&self, branch: &DominatorBranch, progress: &AnalysisProgress) -> Result<Vec<DominatorBranch>, HeapSnapshotError> {
        let inside = |place: &u32| (to_place(*place).saturating_add(1), self.end_of(to_place(*place)));
        let length = branch.places.iter().map(inside).fold(0_usize, |sum, (start, end)| sum.saturating_add(end.saturating_sub(start)));
        self.grouped(branch.places.iter().map(inside), length, progress)
    }

    /// Returns how much of what counts is held only by several objects together: it is below an object that no root holds itself and that no single object
    /// holds either (MEMPROF-073).
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `roots` are those of another snapshot or `progress` is canceled.
    pub fn held_together(&self, roots: &HeapRoots, progress: &AnalysisProgress) -> Result<TypeTotal, HeapSnapshotError> {
        if roots.object_count() != self.objects.object_count() {
            return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Roots, expected: self.objects.object_count(), actual: roots.object_count() });
        }
        let mut meter = progress.begin(self.tree.held_count())?;
        let mut sum = TypeTotal::default();
        for (place, end) in self.outermost_places() {
            if self.object_at(place).is_some_and(|object| !roots.holds(object)) {
                sum = plus(sum, self.weight(place, None));
            }
            meter.advance(end.saturating_sub(place))?;
        }
        meter.finish();
        Ok(sum)
    }

    /// Returns the objects of `branch` themselves, in the order of the tree.
    pub fn objects_of(&self, branch: &DominatorBranch) -> impl Iterator<Item = ObjectNumber> {
        branch.places.iter().filter_map(|place| self.object_at(to_place(*place)))
    }

    /// Returns the outermost objects of `ranges` of places, those of each type together, as branches with something that counts, the largest first. The ranges
    /// have `length` places together.
    fn grouped(
        &self,
        ranges: impl Iterator<Item = (usize, usize)>,
        length: usize,
        progress: &AnalysisProgress,
    ) -> Result<Vec<DominatorBranch>, HeapSnapshotError> {
        let mut meter = progress.begin(length)?;
        let mut found: Vec<DominatorBranch> = Vec::new();
        let mut entries: HashMap<TypeNumber, usize> = HashMap::new();
        for (start, end) in ranges {
            let mut place = start;
            while place < end {
                let next = self.end_of(place);
                meter.advance(next.saturating_sub(place))?;
                let total = self.weight(place, None);
                let kind = self.object_at(place).and_then(|object| self.objects.type_of(object)).filter(|_| total.object_count > 0);
                if let Some(kind) = kind {
                    let has_branches = self.weight(place.saturating_add(1), Some(next)).object_count > 0;
                    let entry = *entries.entry(kind).or_insert(found.len());
                    if entry == found.len() {
                        push_into(&mut found, DominatorBranch { kind, places: Vec::new(), total: TypeTotal::default(), has_branches: false })?;
                    }
                    if let Some(branch) = found.get_mut(entry) {
                        push_into(&mut branch.places, to_number(place))?;
                        branch.total = plus(branch.total, total);
                        branch.has_branches |= has_branches;
                    }
                }
                place = next;
            }
        }
        found.sort_by(|left, right| right.total.bytes.cmp(&left.total.bytes).then(left.kind.cmp(&right.kind)));
        meter.finish();
        Ok(found)
    }

    /// Returns the places of the objects that no single object holds, each with where what it retains ends.
    fn outermost_places(&self) -> impl Iterator<Item = (usize, usize)> {
        let mut place = 0;
        std::iter::from_fn(move || {
            let start = Some(place).filter(|start| *start < self.tree.held_count())?;
            place = self.end_of(start);
            Some((start, place))
        })
    }

    /// Returns the object at `place` in the order of the tree.
    fn object_at(&self, place: usize) -> Option<ObjectNumber> {
        self.tree.order().get(place).copied().map(ObjectNumber::new)
    }

    /// Returns where what the object at `place` retains ends, which is always behind it.
    fn end_of(&self, place: usize) -> usize {
        to_place(read(self.tree.ends(), to_number(place))).max(place.saturating_add(1))
    }

    /// Returns how many objects count from `place` up to `end`, and how large they are. Without an end it is everything that the object at `place` retains.
    /// With one, nobody asks for the bytes, which are 0 when all objects count.
    fn weight(&self, place: usize, end: Option<usize>) -> TypeTotal {
        let last = end.unwrap_or_else(|| self.end_of(place));
        if let Some(sums) = &self.weights.sums {
            let count_at = |at: usize| sums.counts.get(at).copied().map_or(0, u64::from);
            let bytes_at = |at: usize| sums.bytes.get(at).copied().unwrap_or_default();
            return TypeTotal { object_count: count_at(last).saturating_sub(count_at(place)), bytes: bytes_at(last).saturating_sub(bytes_at(place)) };
        }
        let bytes = self.object_at(place).filter(|_| end.is_none()).map_or(0, |object| self.tree.retained_size(object));
        TypeTotal { object_count: to_count(last.saturating_sub(place)), bytes }
    }
}

impl DominatorBranch {
    /// Returns the type of the objects.
    pub const fn kind(&self) -> TypeNumber {
        self.kind
    }

    /// Returns how many objects it puts together. What is below them is not counted.
    pub const fn member_count(&self) -> usize {
        self.places.len()
    }

    /// Returns how many objects would be freed with them, themselves included, and how large these are. For a set only the objects of the set count.
    pub const fn total(&self) -> TypeTotal {
        self.total
    }

    /// Returns whether anything that counts is below them.
    pub const fn has_branches(&self) -> bool {
        self.has_branches
    }
}

/// Returns the sum of `left` and `right`.
const fn plus(left: TypeTotal, right: TypeTotal) -> TypeTotal {
    TypeTotal { object_count: left.object_count.saturating_add(right.object_count), bytes: left.bytes.saturating_add(right.bytes) }
}

/// Checks that `tree` and `objects` are of the same snapshot.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::LengthMismatch`] when they are not.
fn check_objects(tree: &DominatorTree<'_>, objects: &HeapObjects<'_>) -> Result<(), HeapSnapshotError> {
    let (expected, actual) = (objects.object_count(), tree.object_count());
    if expected == actual { Ok(()) } else { Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Dominators, expected, actual }) }
}

#[cfg(test)]
#[path = "../tests/unit/dominator_branches.rs"]
mod tests;
