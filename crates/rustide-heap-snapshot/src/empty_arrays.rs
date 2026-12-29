//! The [`EmptyArrays`] and [`EmptyArray`] types.

use std::cmp::Reverse;

use crate::{
    AnalysisProgress, HeapObjects, HeapSnapshotError, ObjectContents, ObjectNumber, ObjectSet, ObjectShape,
    memory_room::push_into,
    numbers::{to_count, to_place},
};

/// The least own size of an array that is looked at, in bytes (MEMPROF-067).
const LEAST_SIZE: u64 = 1_024;

/// How many bytes of an array are as much work as one object.
const BYTES_FOR_EACH_STEP: usize = 64;

/// The arrays of a snapshot that are nearly empty: at least three quarters of their elements are zero (MEMPROF-067).
#[derive(Debug, Default)]
pub struct EmptyArrays {
    /// The arrays, the one that wastes the most first.
    arrays: Vec<EmptyArray>,
}

/// An array that is nearly empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmptyArray {
    /// The array.
    pub object: ObjectNumber,
    /// How many bytes its elements that are zero take.
    pub wasted_bytes: u64,
}

impl EmptyArrays {
    /// Finds the nearly empty arrays of `set`, whose bytes are in `contents`.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::OutOfMemory`] when there is too little memory, and [`HeapSnapshotError::Canceled`] when `progress` is canceled.
    pub fn find(objects: &HeapObjects<'_>, contents: &ObjectContents, set: &ObjectSet<'_>, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        let mut meter = progress.begin(set.object_count())?;
        let mut arrays = Vec::new();
        for object in set.objects() {
            meter.advance(1)?;
            let layout = objects.type_of(object).and_then(|kind| contents.layouts().get(to_place(kind.get())));
            if objects.size_of(object) < LEAST_SIZE || layout.is_none_or(|known| known.shape != ObjectShape::Array) {
                continue;
            }
            let Some((elements, length)) = contents.values_of(objects, object).and_then(|values| values.element_bytes()) else { continue };
            // An element counts only as a whole: small numbers have zeros in them too.
            let empty = elements.chunks_exact(length).filter(|element| element.iter().all(|byte| *byte == 0)).count().saturating_mul(length);
            if empty > 0 && empty.saturating_mul(4) >= elements.len().saturating_mul(3) {
                push_into(&mut arrays, EmptyArray { object, wasted_bytes: to_count(empty) })?;
            }
            meter.advance(elements.len() / BYTES_FOR_EACH_STEP)?;
        }
        meter.finish();
        arrays.sort_unstable_by_key(|array| (Reverse(array.wasted_bytes), array.object.get()));
        Ok(Self { arrays })
    }

    /// Returns the arrays, the one that wastes the most first.
    pub fn arrays(&self) -> &[EmptyArray] {
        &self.arrays
    }

    /// Returns how many bytes are wasted together.
    pub fn wasted_bytes(&self) -> u64 {
        self.arrays.iter().map(|array| array.wasted_bytes).fold(0, u64::saturating_add)
    }
}

#[cfg(test)]
#[path = "../tests/unit/empty_arrays.rs"]
mod tests;
