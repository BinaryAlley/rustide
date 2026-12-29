//! The [`MemoryComparison`], [`MemoryComparisonState`], [`ObjectSums`] and [`ComparedSnapshots`] types.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::Arc,
};

use rustide_heap_snapshot::{AnalysisProgress, HeapSnapshotError, ObjectComparison, TypeComparison, room_for};

use crate::{HeapType, HeapTypeName, KeptHeap, MemorySnapshotError, MemorySnapshotId, UnfollowedError, object_follower::ObjectFollower};

/// By what a type is found in another heap: its name with whether it is an array, or without a name a number that no type of the other heap has.
type NameKey<'heap> = (Option<Cow<'heap, str>>, u64);

/// Two snapshots of a session compared by type (MEMPROF-041), and object by object when the objects were followed (MEMPROF-043).
#[derive(Debug)]
pub struct MemoryComparison {
    /// The older snapshot.
    pub(crate) before: MemorySnapshotId,
    /// The newer one.
    pub(crate) after: MemorySnapshotId,
    /// Whether it is finished.
    pub(crate) state: MemoryComparisonState,
    /// Which objects are in both, or why that is not known, once it is finished.
    pub(crate) objects: Option<Result<Arc<ObjectComparison>, UnfollowedError>>,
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

/// How many bytes the objects of two snapshots have that are in both, that came between them and that went between them (MEMPROF-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ObjectSums {
    /// The bytes of the objects that are in both.
    pub survived_bytes: u64,
    /// The bytes of the objects that are only in the newer one.
    pub new_bytes: u64,
    /// The bytes of the objects that are only in the older one.
    pub dead_bytes: u64,
}

/// What comparing two snapshots has come to.
#[derive(Debug)]
pub(crate) struct ComparedSnapshots {
    /// The rows of the types.
    pub(crate) types: Arc<[TypeComparison]>,
    /// Which objects are in both, or why that is not known.
    pub(crate) objects: Result<Arc<ObjectComparison>, UnfollowedError>,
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

    /// Returns which objects are in both snapshots, by the rows of [`Self::state`], or why that is not known (MEMPROF-043, MEMPROF-044). It is `None` until the
    /// comparison is finished.
    pub fn objects(&self) -> Option<Result<&Arc<ObjectComparison>, &UnfollowedError>> {
        self.objects.as_ref().map(Result::as_ref)
    }

    /// Returns how many bytes have survived, are new and are dead, when the objects were followed.
    pub fn object_sums(&self) -> Option<ObjectSums> {
        let total = self.objects()?.ok()?.total();
        Some(ObjectSums { survived_bytes: total.surviving.bytes, new_bytes: total.new.bytes, dead_bytes: total.dead.bytes })
    }
}

impl Drop for MemoryComparison {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

/// Finds out which objects of the snapshot `ids.0` with the heap `before` are in the later one `ids.1` with the heap `after` too, by what `follower` knows.
/// `types` is their comparison by type. This waits for the runtime.
///
/// # Errors
///
/// Returns why that is not known.
pub(crate) fn compare_objects(
    ids: (MemorySnapshotId, MemorySnapshotId),
    (before, after): (&KeptHeap, &KeptHeap),
    types: &[TypeComparison],
    follower: Option<&ObjectFollower>,
    progress: &AnalysisProgress,
) -> Result<Arc<ObjectComparison>, UnfollowedError> {
    let trails = follower.ok_or(UnfollowedError::Off)?.trails(ids.0, ids.1, progress)?;
    let (before, after) = (before.objects.objects.as_objects(), after.objects.objects.as_objects());
    Ok(Arc::new(ObjectComparison::find(types, &before, &after, &trails, progress)?))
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
/// A dump tells the types around a nested type and the events do not. So when one heap is from a dump and the other from events, the names are compared
/// without them, and a name that several types of one heap then have is nobody's: each of these types is only in its own heap.
///
/// # Errors
///
/// Returns what [`compare_types`] returns.
pub(crate) fn compare_types_by_name(before: &KeptHeap, after: &KeptHeap, progress: &AnalysisProgress) -> Result<Arc<[TypeComparison]>, HeapSnapshotError> {
    let is_mixed = before.has_contents() != after.has_contents();
    let (mut keys_before, mut keys_after) = (name_keys_of(before, 0, is_mixed)?, name_keys_of(after, 1, is_mixed)?);
    if is_mixed {
        leave_out_repeated(&mut keys_before, &mut keys_after);
    }
    TypeComparison::compare((&keys_before, before.type_totals()), (&keys_after, after.type_totals()), progress).map(Arc::from)
}

/// Returns the key of each type of `heap`, which is on the side `side` of the comparison, 0 or 1. When it `is_mixed`, the names are those of the events.
fn name_keys_of(heap: &KeptHeap, side: u64, is_mixed: bool) -> Result<Vec<NameKey<'_>>, HeapSnapshotError> {
    let mut keys = room_for(heap.types().len())?;
    keys.extend(heap.types().iter().zip(0_u64..).map(|(kind, number)| match &kind.name {
        Some(name) if is_mixed => (Some(Cow::Owned(HeapTypeName::as_in_events(name))), u64::from(kind.is_array)),
        Some(name) => (Some(Cow::Borrowed(name.as_str())), u64::from(kind.is_array)),
        None => (None, key_without_name(number, side)),
    }));
    Ok(keys)
}

/// Returns the number that only the type `number` on the side `side` has.
const fn key_without_name(number: u64, side: u64) -> u64 {
    number.saturating_mul(2).saturating_add(side)
}

/// Takes the name from each of the keys `before` and `after` that one of the two has more than once.
fn leave_out_repeated<'heap>(before: &mut [NameKey<'heap>], after: &mut [NameKey<'heap>]) {
    let repeated: HashSet<NameKey<'heap>> = {
        let mut counts: HashMap<(&NameKey<'heap>, bool), u32> = HashMap::new();
        for (key, is_after) in before.iter().map(|key| (key, false)).chain(after.iter().map(|key| (key, true))) {
            let count = counts.entry((key, is_after)).or_default();
            *count = count.saturating_add(1);
        }
        let several = counts.into_iter().filter(|((key, _), count)| key.0.is_some() && *count > 1);
        several.map(|((key, _), _)| key.clone()).collect()
    };
    for (keys, side) in [(before, 0), (after, 1)] {
        for (key, number) in keys.iter_mut().zip(0_u64..) {
            if repeated.contains(key) {
                *key = (None, key_without_name(number, side));
            }
        }
    }
}
