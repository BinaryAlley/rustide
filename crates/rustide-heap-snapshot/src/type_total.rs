//! The [`TypeTotal`] type.

use crate::{
    AnalysisProgress, HeapObjects, HeapSnapshotError, ObjectNumber, ObjectSet,
    memory_room::filled,
    numbers::{to_number, to_place},
};

/// How many objects of a type there are and how many bytes they take themselves (MEMPROF-050).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TypeTotal {
    /// How many objects.
    pub object_count: u64,
    /// The sum of their own sizes.
    pub bytes: u64,
}

impl TypeTotal {
    /// Returns the total of each type, by its number, over all of `objects`.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled, and [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn of_all(objects: &HeapObjects<'_>, progress: &AnalysisProgress) -> Result<Vec<Self>, HeapSnapshotError> {
        let count = objects.object_count();
        Self::of_each(objects, (0..to_number(count)).map(ObjectNumber::new), count, progress)
    }

    /// Returns the total of each type, by its number, over the objects in `set`.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled, and [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn of_set(objects: &HeapObjects<'_>, set: &ObjectSet<'_>, progress: &AnalysisProgress) -> Result<Vec<Self>, HeapSnapshotError> {
        Self::of_each(objects, set.objects(), set.object_count(), progress)
    }

    /// Returns what `totals` are together.
    pub fn sum(totals: &[Self]) -> Self {
        totals.iter().fold(Self::default(), |sum, total| sum.plus(total.object_count, total.bytes))
    }

    /// Returns the total of each type over the `count` objects that `chosen` gives.
    fn of_each(
        objects: &HeapObjects<'_>,
        chosen: impl Iterator<Item = ObjectNumber>,
        count: usize,
        progress: &AnalysisProgress,
    ) -> Result<Vec<Self>, HeapSnapshotError> {
        let mut meter = progress.begin(count)?;
        let mut totals = filled(Self::default(), objects.type_count())?;
        for object in chosen {
            if let Some(total) = objects.type_of(object).and_then(|number| totals.get_mut(to_place(number.get()))) {
                *total = total.plus(1, objects.size_of(object));
            }
            meter.advance(1)?;
        }
        meter.finish();
        Ok(totals)
    }

    /// Returns this total with `object_count` objects of `bytes` bytes more.
    const fn plus(self, object_count: u64, bytes: u64) -> Self {
        Self { object_count: self.object_count.saturating_add(object_count), bytes: self.bytes.saturating_add(bytes) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/type_total.rs"]
mod tests;
