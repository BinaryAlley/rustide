//! The [`RootDistances`] type.

use crate::{
    AnalysisProgress, HeapRoots, HeapSnapshotError, NumberGroups, ObjectNumber, SnapshotPart,
    memory_room::{collected, filled, push_into},
    numbers::{read, to_place, write},
};

/// What stands in the place of the distance of an object that nothing holds.
const UNHELD: u32 = u32::MAX;

/// How many references each object is away from the nearest object that a root holds. With the references backwards, that gives the shortest path of any
/// object: each next one is a holder that is one nearer.
#[derive(Debug, Clone, Copy)]
pub struct RootDistances<'snapshot> {
    /// The distance of each object, or [`UNHELD`].
    distances: &'snapshot [u32],
}

impl<'snapshot> RootDistances<'snapshot> {
    /// Creates the distances of `object_count` objects from what [`RootDistances::work_out`] has returned.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there are more or fewer, or one is longer than any path can be.
    pub fn new(distances: &'snapshot [u32], object_count: usize, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        let part = SnapshotPart::RootDistances;
        if distances.len() != object_count {
            return Err(HeapSnapshotError::LengthMismatch { part, expected: object_count, actual: distances.len() });
        }
        let mut meter = progress.begin(object_count)?;
        for (place, distance) in distances.iter().enumerate() {
            if *distance != UNHELD && to_place(*distance) >= object_count {
                return Err(HeapSnapshotError::OutOfRange { part, place, number: *distance, count: object_count });
            }
            meter.advance(1)?;
        }
        meter.finish();
        Ok(Self { distances })
    }

    /// Works out the distance of each object. The largest number stands for an object that nothing holds.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `roots` are those of another snapshot, there is too little memory, or `progress` is canceled.
    pub fn work_out(references: &NumberGroups<'_>, roots: &HeapRoots, progress: &AnalysisProgress) -> Result<Vec<u32>, HeapSnapshotError> {
        let count = references.group_count();
        if roots.object_count() != count {
            return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Roots, expected: count, actual: roots.object_count() });
        }
        let mut meter = progress.begin(references.total_member_count())?;
        let mut distances = filled(UNHELD, count)?;
        let mut level = collected(roots.held_objects().iter().copied(), roots.held_objects().len())?;
        for object in &level {
            write(&mut distances, *object, 0);
        }
        let mut next_level = Vec::new();
        let mut distance = 0_u32;
        while !level.is_empty() {
            distance = distance.saturating_add(1);
            for object in level.drain(..) {
                for target in references.members_of(object) {
                    if read(&distances, *target) == UNHELD {
                        write(&mut distances, *target, distance);
                        push_into(&mut next_level, *target)?;
                    }
                    meter.advance(1)?;
                }
            }
            (level, next_level) = (next_level, level);
        }
        meter.finish();
        Ok(distances)
    }

    /// Returns how many references `object` is away from the nearest object that a root holds: 0 when a root holds itself, `None` when nothing does.
    #[inline]
    pub fn distance_of(&self, object: ObjectNumber) -> Option<u32> {
        self.distances.get(to_place(object.get())).copied().filter(|distance| *distance != UNHELD)
    }
}

#[cfg(test)]
#[path = "../tests/unit/root_distances.rs"]
mod tests;
