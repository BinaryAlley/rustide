//! The [`ObjectColumn`] type.

use crate::{
    AnalysisProgress, DominatorTree, HeapObjects, HeapSnapshotError, ObjectNumber, ObjectSet,
    memory_room::{collected, room_for},
    merge_sort::merge_sort,
};

/// What a list of objects is sorted by (MEMPROF-055).
#[derive(Debug, Clone, Copy)]
pub enum ObjectColumn<'snapshot> {
    /// The address.
    Address,
    /// The own size.
    Size,
    /// The retained size, from this tree.
    RetainedSize(DominatorTree<'snapshot>),
}

/// Which end of a sorted list is on top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortDirection {
    /// The smallest comes first.
    Ascending,
    /// The largest comes first.
    Descending,
}

impl ObjectColumn<'_> {
    /// Returns the objects of `set` sorted by this column. Equal ones are in the order of their addresses, in either direction.
    ///
    /// It needs up to 36 bytes for each object of the set while it works, and returns 4 for each.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled, and [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn sort(
        &self,
        set: &ObjectSet<'_>,
        objects: &HeapObjects<'_>,
        direction: SortDirection,
        progress: &AnalysisProgress,
    ) -> Result<Vec<ObjectNumber>, HeapSnapshotError> {
        let count = set.object_count();
        let mut meter = progress.begin(count)?;
        let mut keyed = room_for(count)?;
        for object in set.objects() {
            let value = match self {
                Self::Address => u64::from(object.get()),
                Self::Size => objects.size_of(object),
                Self::RetainedSize(tree) => tree.retained_size(object),
            };
            let key = match direction {
                SortDirection::Ascending => value,
                SortDirection::Descending => !value,
            };
            keyed.push((key, object));
            meter.advance(1)?;
        }
        meter.finish();
        collected(merge_sort(keyed, progress)?.into_iter().map(|(_, object)| object), count)
    }
}

#[cfg(test)]
#[path = "../tests/unit/object_column.rs"]
mod tests;
