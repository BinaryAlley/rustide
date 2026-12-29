//! The [`RetentionGroups`], [`RetentionGroup`] and [`ShortestPaths`] types.

use std::{collections::HashMap, hash::Hash, iter};

use crate::{
    AnalysisProgress, HeapObjects, HeapSnapshotError, NumberGroups, NumberGroupsBuffer, ObjectNumber, ObjectSet, RootDistances, SnapshotPart, TypeNumber,
    TypeTotal,
    memory_room::{collected, filled, push_into, refused},
    numbers::{read, to_number, to_place, write},
    object_bits::ObjectBits,
};

/// How often the number of types that are looked at is doubled, from one on: the 32 nearest to an object count (MEMPROF-076).
const DOUBLINGS: u32 = 5;

/// What stands behind the last type of a path to a root.
const ROOT: u32 = u32::MAX;

/// What stands behind the type of an object that nothing holds.
const UNHELD: u32 = u32::MAX - 1;

/// The shortest path of each object of a heap to a root. Where several are equally short, it is the one through the holder with the lowest address, so that
/// paths which have met stay together.
#[derive(Debug, Clone, Copy)]
pub struct ShortestPaths<'snapshot> {
    /// The objects that refer to each object.
    holders: NumberGroups<'snapshot>,
    /// How far each object is away from a root.
    distances: RootDistances<'snapshot>,
}

/// The objects of a set, those together that are of one type and are held in the same way (MEMPROF-076).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RetentionGroups {
    /// The groups, the largest first.
    groups: Vec<RetentionGroup>,
    /// The objects of each group.
    members: NumberGroupsBuffer,
}

/// Objects of one type whose shortest paths to a root go through the same types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionGroup {
    /// The type.
    pub kind: TypeNumber,
    /// How many objects there are, and how large they are.
    pub total: TypeTotal,
    /// Which entry of the members it has.
    pub entry: u32,
}

/// The different rows of types on the paths, each as its first type and the row behind that.
#[derive(Debug, Default)]
struct TypeRows {
    /// The first type of each row.
    types: Vec<u32>,
    /// The number of the row behind it, or what stands behind the last type.
    behind: Vec<u32>,
    /// The number of each row.
    numbers: HashMap<(u32, u32), u32>,
}

impl<'snapshot> ShortestPaths<'snapshot> {
    /// Creates the paths from what refers to each object and from how far each is away from a root.
    pub const fn new(holders: NumberGroups<'snapshot>, distances: RootDistances<'snapshot>) -> Self {
        Self { holders, distances }
    }

    /// Returns the object behind `object` on its path, or `None` when a root holds it or nothing does.
    pub fn next(&self, object: ObjectNumber) -> Option<ObjectNumber> {
        let nearer = self.distances.distance_of(object)?.checked_sub(1)?;
        self.holders.members_of(object.get()).iter().copied().map(ObjectNumber::new).find(|holder| self.distances.distance_of(*holder) == Some(nearer))
    }

    /// Returns the objects on the path of `object`, itself first.
    pub fn path_of(&self, object: ObjectNumber) -> impl Iterator<Item = ObjectNumber> {
        iter::successors(Some(object), |present| self.next(*present))
    }

    /// Returns two of `members` whose paths have the fewest objects in common, or one when there is no other.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn most_different(&self, members: &[u32], progress: &AnalysisProgress) -> Result<Vec<ObjectNumber>, HeapSnapshotError> {
        let Some((first, others)) = members.split_first() else { return Ok(Vec::new()) };
        let first = ObjectNumber::new(*first);
        let mut meter = progress.begin(members.len())?;
        // Paths that have met stay together, so the one that meets the first path last of all has the fewest objects in common with any other.
        let mut own_places = HashMap::new();
        for (place, object) in self.path_of(first).enumerate() {
            own_places.try_reserve(1).map_err(|_| refused::<(u32, usize)>(own_places.len()))?;
            own_places.insert(object.get(), place);
            meter.advance(1)?;
        }
        let mut seen = ObjectBits::new(self.holders.group_count())?;
        let mut best: Option<(usize, ObjectNumber)> = None;
        for other in others {
            let mut meeting = Some(usize::MAX);
            for object in self.path_of(ObjectNumber::new(*other)) {
                if let Some(place) = own_places.get(&object.get()) {
                    meeting = Some(*place);
                    break;
                }
                if !seen.insert(object.get()) {
                    // From here on it is the path of one that was looked at before.
                    meeting = None;
                    break;
                }
                meter.advance(1)?;
            }
            if let Some(place) = meeting.filter(|place| best.is_none_or(|(farthest, _)| *place > farthest)) {
                best = Some((place, ObjectNumber::new(*other)));
            }
        }
        meter.finish();
        let second = best.map(|(_, object)| object).or_else(|| others.first().copied().map(ObjectNumber::new));
        Ok([Some(first), second].into_iter().flatten().collect())
    }
}

impl RetentionGroups {
    /// Groups the objects of `set`. Those that nothing holds are in groups of their own.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `paths` belong to another snapshot than `objects`, there is too little memory, or `progress` is canceled.
    pub fn work_out(set: &ObjectSet<'_>, objects: &HeapObjects<'_>, paths: &ShortestPaths<'_>, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        let (expected, actual) = (objects.object_count(), paths.holders.group_count());
        if expected != actual {
            return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::References, expected, actual });
        }
        let (rows, row_of) = TypeRows::of_objects(objects, paths, progress)?;
        let near = rows.numbers_of_near_types()?;
        // The groups are numbered in the order of their first objects.
        let mut numbers = HashMap::new();
        let mut groups: Vec<RetentionGroup> = Vec::new();
        let (mut keys, mut chosen) = (Vec::new(), Vec::new());
        let mut meter = progress.begin(set.object_count())?;
        for object in set.objects() {
            let Some(kind) = objects.type_of(object) else { continue };
            let entry = numbered(&mut numbers, read(&near, read(&row_of, object.get())))?;
            if to_place(entry) == groups.len() {
                push_into(&mut groups, RetentionGroup { kind, total: TypeTotal::default(), entry })?;
            }
            if let Some(group) = groups.get_mut(to_place(entry)) {
                group.total.object_count = group.total.object_count.saturating_add(1);
                group.total.bytes = group.total.bytes.saturating_add(objects.size_of(object));
            }
            push_into(&mut keys, entry)?;
            push_into(&mut chosen, object.get())?;
            meter.advance(1)?;
        }
        meter.finish();
        let mut members = NumberGroupsBuffer::by_key(&keys, groups.len(), progress)?;
        members.members = collected(members.members.iter().map(|member| read(&chosen, *member)), chosen.len())?.into();
        let size = |group: &RetentionGroup| (group.total.bytes, group.total.object_count);
        groups.sort_by(|left, right| size(right).cmp(&size(left)).then(left.entry.cmp(&right.entry)));
        Ok(Self { groups, members })
    }

    /// Returns the groups, the largest first.
    pub fn groups(&self) -> &[RetentionGroup] {
        &self.groups
    }

    /// Returns the numbers of the objects in the group at `place`, rising.
    pub fn members_of(&self, place: usize) -> &[u32] {
        self.groups.get(place).map_or(&[], |group| self.members.as_groups().members_of(group.entry))
    }
}

impl TypeRows {
    /// Returns the rows of types on the paths of all objects, and which of them each object has.
    fn of_objects(objects: &HeapObjects<'_>, paths: &ShortestPaths<'_>, progress: &AnalysisProgress) -> Result<(Self, Vec<u32>), HeapSnapshotError> {
        let count = objects.object_count();
        let mut rows = Self::default();
        let mut row_of = filled(ROOT, count)?;
        let mut meter = progress.begin(count)?;
        let mut waiting = Vec::new();
        for number in 0..to_number(count) {
            // First the path up to an object that has its row already, and then back.
            let mut present = Some(ObjectNumber::new(number));
            while let Some(object) = present.filter(|object| read(&row_of, object.get()) == ROOT) {
                push_into(&mut waiting, object)?;
                present = paths.next(object);
            }
            while let Some(object) = waiting.pop() {
                let kind = objects.type_of(object).map_or(0, TypeNumber::get);
                let behind = match paths.next(object) {
                    Some(holder) => read(&row_of, holder.get()),
                    None if paths.distances.distance_of(object).is_some() => ROOT,
                    None => UNHELD,
                };
                let is_same_type = rows.types.get(to_place(behind)) == Some(&kind);
                let row = if is_same_type { behind } else { rows.number_of(kind, behind)? };
                write(&mut row_of, object.get(), row);
                meter.advance(1)?;
            }
        }
        meter.finish();
        Ok((rows, row_of))
    }

    /// Returns the number of the row that begins with the type `kind` and goes on as the row `behind`.
    fn number_of(&mut self, kind: u32, behind: u32) -> Result<u32, HeapSnapshotError> {
        let number = numbered(&mut self.numbers, (kind, behind))?;
        if to_place(number) == self.types.len() {
            push_into(&mut self.types, kind)?;
            push_into(&mut self.behind, behind)?;
        }
        Ok(number)
    }

    /// Returns for each row a number that it shares with all whose nearest types are the same.
    fn numbers_of_near_types(&self) -> Result<Vec<u32>, HeapSnapshotError> {
        // Each step looks at twice as many types as the one before: two rows are the same when their first halves are and what lies behind these.
        let mut near = collected(self.types.iter().copied(), self.types.len())?;
        let mut behind = collected(self.behind.iter().copied(), self.behind.len())?;
        for _ in 0..DOUBLINGS {
            let mut numbers = HashMap::new();
            let mut doubled = filled(0, near.len())?;
            let mut farther = filled(0, near.len())?;
            for (row, (first, next)) in (0_u32..).zip(near.iter().zip(&behind)) {
                let is_end = *next >= UNHELD;
                let second = if is_end { *next } else { read(&near, *next) };
                write(&mut doubled, row, numbered(&mut numbers, (*first, second))?);
                write(&mut farther, row, if is_end { *next } else { read(&behind, *next) });
            }
            (near, behind) = (doubled, farther);
        }
        Ok(near)
    }
}

/// Returns the number of `key` in `numbers`, which is the next one when it has none yet.
fn numbered<Key: Eq + Hash>(numbers: &mut HashMap<Key, u32>, key: Key) -> Result<u32, HeapSnapshotError> {
    let next = to_number(numbers.len());
    numbers.try_reserve(1).map_err(|_| refused::<(Key, u32)>(numbers.len()))?;
    Ok(*numbers.entry(key).or_insert(next))
}

#[cfg(test)]
#[path = "../tests/unit/retention_groups.rs"]
mod tests;
