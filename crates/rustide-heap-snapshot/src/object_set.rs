//! The [`ObjectSet`] type.

use std::borrow::Cow;

use crate::{HeapSnapshotError, ObjectNumber, memory_room::collected, object_bits::ObjectBits};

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
        }
    }

    /// Returns the objects of the set: those of a range in its order, others in the order of their addresses.
    pub fn objects(&self) -> impl Iterator<Item = ObjectNumber> {
        let (list, bits) = match &self.0 {
            Members::Listed(list) => (list.as_ref(), None),
            Members::Marked(bits) => (&[][..], Some(bits)),
        };
        list.iter().copied().chain(bits.into_iter().flat_map(ObjectBits::numbers)).map(ObjectNumber::new)
    }
}

impl ObjectSet<'static> {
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
