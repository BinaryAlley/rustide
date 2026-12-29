//! The [`HeapObjects`] type.

use std::sync::Arc;

use crate::{
    AnalysisProgress, HeapSnapshotError, NumberArray, ObjectAddresses, ObjectNumber, ObjectSizes, ObjectSizesBuffer, SnapshotPart, TypeNumber,
    number_groups::check_numbers,
    numbers::{to_count, to_number, to_place},
};

/// The most objects that a snapshot may have (MEMPROF-124).
pub const MAXIMUM_OBJECT_COUNT: usize = 1_000_000_000;

/// The most types that a snapshot may have (MEMPROF-124).
pub const MAXIMUM_TYPE_COUNT: usize = 1_000_000;

/// The objects of a snapshot in the order of their addresses: where each is, of what type and how large.
#[derive(Debug, Clone, Copy)]
pub struct HeapObjects<'snapshot> {
    /// The address of each object.
    addresses: &'snapshot [u64],
    /// The type of each object.
    types: &'snapshot [u32],
    /// The size of each object.
    sizes: ObjectSizes<'snapshot>,
    /// How many types there are.
    type_count: usize,
}

impl<'snapshot> HeapObjects<'snapshot> {
    /// Creates the objects from the address, the type and the size of each. The addresses have to rise and the types to be below `type_count`.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when the arrays do not fit together, or there are too many objects or types.
    pub fn new(
        addresses: &'snapshot [u64],
        types: &'snapshot [u32],
        sizes: ObjectSizes<'snapshot>,
        type_count: usize,
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        let expected = sizes.object_count();
        check_object_count(expected)?;
        if type_count > MAXIMUM_TYPE_COUNT {
            return Err(HeapSnapshotError::TooMany { part: SnapshotPart::Types, limit: to_count(MAXIMUM_TYPE_COUNT), count: to_count(type_count) });
        }
        for (part, actual) in [(SnapshotPart::Addresses, addresses.len()), (SnapshotPart::Types, types.len())] {
            if actual != expected {
                return Err(HeapSnapshotError::LengthMismatch { part, expected, actual });
            }
        }
        let mut meter = progress.begin(expected.saturating_mul(2))?;
        let mut previous = None;
        for (place, address) in addresses.iter().enumerate() {
            if previous >= Some(address) {
                return Err(HeapSnapshotError::NotRising { part: SnapshotPart::Addresses, place });
            }
            previous = Some(address);
            meter.advance(1)?;
        }
        check_numbers(SnapshotPart::Types, types, type_count, &mut meter)?;
        meter.finish();
        Ok(Self { addresses, types, sizes, type_count })
    }

    /// Returns how many objects there are.
    pub const fn object_count(&self) -> usize {
        self.addresses.len()
    }

    /// Returns how many types there are.
    pub const fn type_count(&self) -> usize {
        self.type_count
    }

    /// Returns the address of `object`, or `None` when it is not there.
    pub fn address_of(&self, object: ObjectNumber) -> Option<u64> {
        self.addresses.get(to_place(object.get())).copied()
    }

    /// Returns the type of `object`, or `None` when it is not there.
    #[inline]
    pub fn type_of(&self, object: ObjectNumber) -> Option<TypeNumber> {
        self.types.get(to_place(object.get())).copied().map(TypeNumber::new)
    }

    /// Returns the own size of `object` in bytes; 0 when it is not there.
    #[inline]
    pub fn size_of(&self, object: ObjectNumber) -> u64 {
        self.sizes.size_of(object)
    }

    /// Returns the object that begins at `address`.
    pub fn object_at(&self, address: u64) -> Option<ObjectNumber> {
        self.addresses.binary_search(&address).ok().map(|place| ObjectNumber::new(to_number(place)))
    }

    /// Returns the object that has `address` inside of it, as some local variables point to one.
    pub fn object_around(&self, address: u64) -> Option<ObjectNumber> {
        let place = self.addresses.partition_point(|start| *start <= address).checked_sub(1)?;
        let (start, object) = (self.addresses.get(place)?, ObjectNumber::new(to_number(place)));
        (address == *start || address.saturating_sub(*start) < self.size_of(object)).then_some(object)
    }
}

/// The arrays of [`HeapObjects`] for whoever keeps them in memory. They were checked once, so looking at them costs nothing. The default has no objects.
#[derive(Debug, Clone, Default)]
pub struct HeapObjectsBuffer {
    /// The address of each object.
    addresses: Arc<ObjectAddresses>,
    /// The type of each object.
    types: NumberArray<u32>,
    /// The size of each object.
    sizes: ObjectSizesBuffer,
    /// How many types there are.
    type_count: usize,
}

impl HeapObjectsBuffer {
    /// Creates the arrays from the address, the type and the size of each object, as [`HeapObjects::new`] does.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`HeapObjects::new`].
    pub fn new(
        addresses: Arc<ObjectAddresses>,
        types: impl Into<NumberArray<u32>>,
        sizes: ObjectSizesBuffer,
        type_count: usize,
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        let types = types.into();
        HeapObjects::new(addresses.as_slice(), &types, sizes.as_sizes(), type_count, progress)?;
        Ok(Self { addresses, types, sizes, type_count })
    }

    /// Returns the objects.
    pub fn as_objects(&self) -> HeapObjects<'_> {
        HeapObjects { addresses: self.addresses.as_slice(), types: &self.types, sizes: self.sizes.as_sizes(), type_count: self.type_count }
    }

    /// Returns the address of each object by its number.
    pub fn addresses(&self) -> &[u64] {
        self.addresses.as_slice()
    }

    /// Returns the arrays with the size of each object, to be written to a file.
    pub const fn size_arrays(&self) -> &ObjectSizesBuffer {
        &self.sizes
    }

    /// Returns the type of each object by its number.
    pub fn types(&self) -> &[u32] {
        &self.types
    }

    /// Returns the size of each object.
    pub fn sizes(&self) -> ObjectSizes<'_> {
        self.sizes.as_sizes()
    }
}

/// Checks that `count` objects are not too many.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::TooMany`] when they are.
pub(crate) fn check_object_count(count: usize) -> Result<(), HeapSnapshotError> {
    if count > MAXIMUM_OBJECT_COUNT {
        return Err(HeapSnapshotError::TooMany { part: SnapshotPart::Addresses, limit: to_count(MAXIMUM_OBJECT_COUNT), count: to_count(count) });
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/heap_objects.rs"]
mod tests;
