//! The [`MemoryComparison`] and [`MemoryComparisonState`] types.

use std::{collections::HashMap, sync::Arc};

use rustide_heap_snapshot::{AnalysisProgress, HeapSnapshotError, TypeComparison};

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

/// Compares the heap `before` with the later heap `after` of the same program by type.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled.
pub(crate) fn compare_types(before: &KeptHeap, after: &KeptHeap, progress: &AnalysisProgress) -> Result<Vec<TypeComparison>, HeapSnapshotError> {
    let names: HashMap<_, _> = before.types().iter().map(|kind| (kind.id, kind.name.as_deref())).collect();
    // The runtime can use the number of a type again after it was unloaded, which shows only by the name.
    let is_another = |kind: &HeapType| {
        let earlier = names.get(&kind.id).copied().flatten();
        earlier.zip(kind.name.as_deref()).is_some_and(|(earlier, later)| earlier != later)
    };
    let keys_before: Vec<_> = before.types().iter().map(|kind| (kind.id, false)).collect();
    let keys_after: Vec<_> = after.types().iter().map(|kind| (kind.id, is_another(kind))).collect();
    TypeComparison::compare((&keys_before, before.type_totals()), (&keys_after, after.type_totals()), progress)
}
