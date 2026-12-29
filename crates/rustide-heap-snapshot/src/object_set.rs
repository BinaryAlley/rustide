//! The [`ObjectSet`] type.

use std::borrow::Cow;

use crate::{
    HeapSnapshotError, ObjectNumber,
    memory_room::collected,
    numbers::{to_number, to_place},
    object_bits::ObjectBits,
};

/// A set of more objects than this part of the snapshot, one in so many, takes less memory as bits than as a list (MEMPROF-121).
const OBJECTS_FOR_EACH_LISTED: usize = 32;

/// Objects that belong together, such as all of one type or all that one object retains (MEMPROF-121).
#[derive(Debug, Clone)]
pub struct ObjectSet<'snapshot>(Members<'snapshot>);

/// How the objects of a set are kept.
#[derive(Debug, Clone)]
enum Members<'snapshot> {
    /// As a list, or a range of an array of the snapshot.
    Listed(Cow<'snapshot, [u32]>),
    /// As one bit for each object of the snapshot.
    Marked(ObjectBits),
    /// All of the snapshot, which has so many.
    Every(u32),
}

impl<'snapshot> ObjectSet<'snapshot> {
    /// Creates the set of the objects in `range`, a part of an array of the snapshot that has each of them once, such as the objects of a type.
    pub const fn from_range(range: &'snapshot [u32]) -> Self {
        Self(Members::Listed(Cow::Borrowed(range)))
    }

    /// Returns how many objects are in the set.
    pub fn object_count(&self) -> usize {
        match &self.0 {
            Members::Listed(list) => list.len(),
            Members::Marked(bits) => bits.count(),
            Members::Every(count) => to_place(*count),
        }
    }

    /// Returns the set as one bit for each of the `object_count` objects of the snapshot, for whoever asks for many objects whether they are in it.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn as_bits(&self, object_count: usize) -> Result<ObjectBits, HeapSnapshotError> {
        if let Members::Marked(bits) = &self.0 {
            return Ok(bits.clone());
        }
        let mut bits = ObjectBits::new(object_count)?;
        for object in self.objects() {
            bits.insert(object.get());
        }
        Ok(bits)
    }

    /// Returns the objects of the set: those of a range in its order, others in the order of their addresses.
    pub fn objects(&self) -> impl Iterator<Item = ObjectNumber> {
        let (list, bits, count) = match &self.0 {
            Members::Listed(list) => (list.as_ref(), None, 0),
            Members::Marked(bits) => (&[][..], Some(bits), 0),
            Members::Every(count) => (&[][..], None, *count),
        };
        list.iter().copied().chain(bits.into_iter().flat_map(ObjectBits::numbers)).chain(0..count).map(ObjectNumber::new)
    }
}

impl Default for ObjectSet<'_> {
    /// Creates a set without an object.
    fn default() -> Self {
        Self::from_range(&[])
    }
}

impl ObjectSet<'static> {
    /// Creates the set of all objects of a snapshot that has `object_count`.
    pub fn every(object_count: usize) -> Self {
        Self(Members::Every(to_number(object_count)))
    }

    /// Creates the set of `chosen`, which can be in any order and can have one twice, in a snapshot with `object_count` objects. One that this does not have
    /// is left out.
    ///
    /// # Errors
    ///
    /// Returns what `chosen` does, or [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn of_chosen(object_count: usize, chosen: impl Iterator<Item = Result<ObjectNumber, HeapSnapshotError>>) -> Result<Self, HeapSnapshotError> {
        let mut bits = ObjectBits::new(object_count)?;
        for object in chosen {
            bits.insert(object?.get());
        }
        Self::from_bits(bits)
    }

    /// Creates the set of the objects in `bits`, as a list when it is small.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::OutOfMemory`] when there is too little memory for the list.
    pub(crate) fn from_bits(bits: ObjectBits) -> Result<Self, HeapSnapshotError> {
        let count = bits.count();
        let is_large = count > bits.object_count() / OBJECTS_FOR_EACH_LISTED;
        Ok(Self(if is_large { Members::Marked(bits) } else { Members::Listed(Cow::Owned(collected(bits.numbers(), count)?)) }))
    }
}

#[cfg(test)]
#[path = "../tests/unit/object_set.rs"]
mod tests;
