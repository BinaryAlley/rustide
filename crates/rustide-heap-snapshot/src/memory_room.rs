//! Taking memory for the arrays of a snapshot, which the operating system can refuse (MEMPROF-125).
//!
//! `vec!`, `Vec::with_capacity` and `collect` end the whole process then, with everything in it that is not saved. So no array here that grows with the
//! number of objects, references, roots or types is made with them.

use crate::{HeapSnapshotError, numbers::to_count};

/// Returns an empty vector with room for exactly `count` values.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::OutOfMemory`] when there is not so much memory.
///
/// # Examples
///
/// ```
/// use rustide_heap_snapshot::{HeapSnapshotError, room_for};
///
/// let mut addresses = room_for::<u64>(2)?;
/// addresses.extend([0x1000, 0x2000]);
/// assert_eq!(
///     room_for::<u64>(usize::MAX),
///     Err(HeapSnapshotError::OutOfMemory { bytes: u64::MAX })
/// );
/// # Ok::<(), HeapSnapshotError>(())
/// ```
pub fn room_for<Value>(count: usize) -> Result<Vec<Value>, HeapSnapshotError> {
    let mut values = Vec::new();
    values.try_reserve_exact(count).map_err(|_| refused::<Value>(count))?;
    Ok(values)
}

/// Adds `value` to `values`, which take more memory when they have no room left.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::OutOfMemory`] when there is no more memory. The values are as they were then.
pub fn push_into<Value>(values: &mut Vec<Value>, value: Value) -> Result<(), HeapSnapshotError> {
    if values.len() == values.capacity() {
        let wanted = values.len().saturating_mul(2).max(1);
        values.try_reserve(1).map_err(|_| refused::<Value>(wanted))?;
    }
    values.push(value);
    Ok(())
}

/// Returns a vector with `value` `count` times.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::OutOfMemory`] when there is not so much memory.
pub(crate) fn filled<Value: Clone>(value: Value, count: usize) -> Result<Vec<Value>, HeapSnapshotError> {
    let mut values = room_for(count)?;
    values.resize(count, value);
    Ok(values)
}

/// Returns a vector with the at most `count` items of `items`. More than that would take more memory without a check.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::OutOfMemory`] when there is not so much memory.
pub(crate) fn collected<Value>(items: impl Iterator<Item = Value>, count: usize) -> Result<Vec<Value>, HeapSnapshotError> {
    let mut values = room_for(count)?;
    values.extend(items);
    Ok(values)
}

/// Returns the error for `count` values that got no memory.
pub(crate) fn refused<Value>(count: usize) -> HeapSnapshotError {
    HeapSnapshotError::OutOfMemory { bytes: to_count(count.saturating_mul(size_of::<Value>())) }
}

#[cfg(test)]
#[path = "../tests/unit/memory_room.rs"]
mod tests;
