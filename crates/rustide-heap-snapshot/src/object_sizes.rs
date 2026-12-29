//! The [`ObjectSizes`] type.

use crate::{
    AnalysisProgress, HeapSnapshotError, NumberArray, ObjectNumber, SnapshotPart,
    memory_room::{push_into, room_for},
    numbers::{to_number, to_place},
};

/// The most bytes that all objects of a snapshot may have together. It is far beyond any address space, and keeps sums and differences of sizes from
/// overflowing.
pub const MAXIMUM_TOTAL_SIZE: u64 = 1 << 62;

/// What stands in the place of a size that needs more than 32 bits.
const LARGE: u32 = u32::MAX;

/// The own size of each object in bytes, with those that need more than 32 bits in a list of their own (MEMPROF-120).
#[derive(Debug, Clone, Copy)]
pub struct ObjectSizes<'snapshot> {
    /// The size of each object, or [`LARGE`].
    sizes: &'snapshot [u32],
    /// The objects with large sizes, in order.
    large_objects: &'snapshot [u32],
    /// Their sizes.
    large_sizes: &'snapshot [u64],
}

impl<'snapshot> ObjectSizes<'snapshot> {
    /// Creates the sizes from `sizes`, in which the largest number stands for a size that is in `large_sizes`, at the place where the object is in
    /// `large_objects`.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when the list of large sizes does not fit to the marks, or all sizes together are too large.
    pub fn new(
        sizes: &'snapshot [u32],
        large_objects: &'snapshot [u32],
        large_sizes: &'snapshot [u64],
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        let part = SnapshotPart::LargeSizes;
        if large_objects.len() != large_sizes.len() {
            return Err(HeapSnapshotError::LengthMismatch { part, expected: large_objects.len(), actual: large_sizes.len() });
        }
        let mut meter = progress.begin(sizes.len())?;
        let mut mark_count = 0_usize;
        let mut total = 0_u64;
        for size in sizes {
            if *size == LARGE {
                mark_count = mark_count.saturating_add(1);
            } else {
                total = total.saturating_add(u64::from(*size));
            }
            meter.advance(1)?;
        }
        if mark_count != large_objects.len() {
            return Err(HeapSnapshotError::LengthMismatch { part, expected: mark_count, actual: large_objects.len() });
        }
        let mut previous = None;
        for (place, (object, size)) in large_objects.iter().zip(large_sizes).enumerate() {
            match sizes.get(to_place(*object)) {
                None => return Err(HeapSnapshotError::OutOfRange { part, place, number: *object, count: sizes.len() }),
                Some(mark) if *mark != LARGE => return Err(HeapSnapshotError::Contradiction { part, place }),
                Some(_) if previous >= Some(*object) => return Err(HeapSnapshotError::NotRising { part, place }),
                Some(_) => (previous, total) = (Some(*object), total.saturating_add(*size)),
            }
            meter.advance(1)?;
        }
        check_total(total)?;
        meter.finish();
        Ok(Self { sizes, large_objects, large_sizes })
    }

    /// Returns how many objects there are.
    pub const fn object_count(&self) -> usize {
        self.sizes.len()
    }

    /// Returns the size of `object` in bytes; 0 when it is not there.
    #[inline]
    pub fn size_of(&self, object: ObjectNumber) -> u64 {
        match self.sizes.get(to_place(object.get())) {
            None => 0,
            Some(size) if *size == LARGE => self.large_size_of(object),
            Some(size) => u64::from(*size),
        }
    }

    /// Returns the size of `object` from the list of large ones.
    fn large_size_of(&self, object: ObjectNumber) -> u64 {
        let place = self.large_objects.binary_search(&object.get()).ok();
        place.and_then(|place| self.large_sizes.get(place)).copied().unwrap_or(0)
    }
}

/// The arrays of [`ObjectSizes`] as they were worked out, to be written to a file or used from memory. The default has no objects.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObjectSizesBuffer {
    /// The size of each object, or the largest number for a large one.
    pub sizes: NumberArray<u32>,
    /// The objects with large sizes, in order.
    pub large_objects: NumberArray<u32>,
    /// Their sizes.
    pub large_sizes: NumberArray<u64>,
}

impl ObjectSizesBuffer {
    /// Creates the arrays for the size of each object in `sizes`.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when all sizes together are too large, there is too little memory, or `progress` is canceled.
    pub fn new(sizes: &[u64], progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        let mut meter = progress.begin(sizes.len())?;
        let (mut short_sizes, mut large_objects, mut large_sizes) = (room_for(sizes.len())?, Vec::new(), Vec::new());
        let mut total = 0_u64;
        for (place, size) in sizes.iter().enumerate() {
            let short = u32::try_from(*size).unwrap_or(LARGE);
            if short == LARGE {
                push_into(&mut large_objects, to_number(place))?;
                push_into(&mut large_sizes, *size)?;
            }
            short_sizes.push(short);
            total = total.saturating_add(*size);
            meter.advance(1)?;
        }
        check_total(total)?;
        meter.finish();
        Ok(Self { sizes: short_sizes.into(), large_objects: large_objects.into(), large_sizes: large_sizes.into() })
    }

    /// Returns the sizes. Arrays that were worked out by this crate fit together; others are checked by [`ObjectSizes::new`].
    pub fn as_sizes(&self) -> ObjectSizes<'_> {
        ObjectSizes { sizes: &self.sizes, large_objects: &self.large_objects, large_sizes: &self.large_sizes }
    }
}

/// Checks that `total` bytes are not too many for all objects together.
fn check_total(total: u64) -> Result<(), HeapSnapshotError> {
    if total > MAXIMUM_TOTAL_SIZE {
        return Err(HeapSnapshotError::TooMany { part: SnapshotPart::Bytes, limit: MAXIMUM_TOTAL_SIZE, count: total });
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/object_sizes.rs"]
mod tests;
