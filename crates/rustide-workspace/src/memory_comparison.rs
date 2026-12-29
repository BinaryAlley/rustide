//! The [`MemoryComparison`] and [`MemoryComparisonState`] types.

use std::{collections::HashMap, sync::Arc};

use rustide_heap_snapshot::{AnalysisProgress, HeapSnapshotError, TypeComparison, room_for};

use crate::{HeapType, KeptHeap, MemorySnapshotError, MemorySnapshotId};

/// Two snapshots of a session compared by type (MEMPROF-041).
#[derive(Debug)]
pub struct MemoryComparison {
    /// The older snapshot.
    pub(crate) before: MemorySnapshotId,
    /// The newer one.
    pub(crate) after: MemorySnapshotId,
    /// Whether it is finished.
    pub(crate) state: MemoryComparisonState,
    /// Which comparison of the session it is.
    pub(crate) number: u64,
    /// The way to end it early.
    pub(crate) progress: Arc<AnalysisProgress>,
}

/// Whether a comparison is finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryComparisonState {
    /// It is being worked out.
    Working,
    /// The rows with the largest growth in bytes on top.
    Finished(Arc<[TypeComparison]>),
    /// It has failed.
    Failed(MemorySnapshotError),
}

impl MemoryComparison {
    /// Returns the older snapshot.
    pub const fn before(&self) -> MemorySnapshotId {
        self.before
    }

    /// Returns the newer one.
    pub const fn after(&self) -> MemorySnapshotId {
        self.after
    }

    /// Returns whether it is finished, and its rows.
    pub const fn state(&self) -> &MemoryComparisonState {
        &self.state
    }
}

impl Drop for MemoryComparison {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

/// Compares the heap `before` with the later heap `after` of the same program by type. There can be two million rows, so that the session gets them as it
/// shows them, and copies nothing on the UI thread.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled, and [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
pub(crate) fn compare_types(before: &KeptHeap, after: &KeptHeap, progress: &AnalysisProgress) -> Result<Arc<[TypeComparison]>, HeapSnapshotError> {
    let names: HashMap<_, _> = before.types().iter().map(|kind| (kind.id, kind.name.as_deref())).collect();
    // The runtime can use the number of a type again after it was unloaded, which shows only by the name.
    let is_another = |kind: &HeapType| {
        let earlier = names.get(&kind.id).copied().flatten();
        earlier.zip(kind.name.as_deref()).is_some_and(|(earlier, later)| earlier != later)
    };
    let (mut keys_before, mut keys_after) = (room_for(before.types().len())?, room_for(after.types().len())?);
    keys_before.extend(before.types().iter().map(|kind| (kind.id, false)));
    keys_after.extend(after.types().iter().map(|kind| (kind.id, is_another(kind))));
    TypeComparison::compare((&keys_before, before.type_totals()), (&keys_after, after.type_totals()), progress).map(Arc::from)
}

/// Compares the heap `before` with the heap `after` of another session by type (MEMPROF-045). The runtimes gave the types other numbers, so they are the same
/// when they have the same name. A type without a name is only in its own heap.
///
/// # Errors
///
/// Returns what [`compare_types`] returns.
pub(crate) fn compare_types_by_name(before: &KeptHeap, after: &KeptHeap, progress: &AnalysisProgress) -> Result<Arc<[TypeComparison]>, HeapSnapshotError> {
    fn keys_of(heap: &KeptHeap, side: u64) -> Result<Vec<(Option<&str>, u64)>, HeapSnapshotError> {
        let mut keys = room_for(heap.types().len())?;
        keys.extend(heap.types().iter().zip(0_u64..).map(|(kind, number)| match &kind.name {
            Some(name) => (Some(name.as_str()), u64::from(kind.is_array)),
            None => (None, number.saturating_mul(2).saturating_add(side)),
        }));
        Ok(keys)
    }
    let (keys_before, keys_after) = (keys_of(before, 0)?, keys_of(after, 1)?);
    TypeComparison::compare((&keys_before, before.type_totals()), (&keys_after, after.type_totals()), progress).map(Arc::from)
}
