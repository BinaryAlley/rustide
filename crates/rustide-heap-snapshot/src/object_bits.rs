//! The [`ObjectBits`] type.

use std::iter;

use crate::{HeapSnapshotError, memory_room::filled, numbers::to_place};

/// A set of objects with one bit for each object of the snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ObjectBits {
    /// The bits, 64 objects in each word.
    words: Vec<u64>,
    /// How many objects the snapshot has.
    object_count: usize,
}

impl ObjectBits {
    /// Creates an empty set for a snapshot with `object_count` objects.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub(crate) fn new(object_count: usize) -> Result<Self, HeapSnapshotError> {
        Ok(Self { words: filled(0, object_count.div_ceil(64))?, object_count })
    }

    /// Adds `object` and returns whether it was not in the set before. One that the snapshot does not have is not added.
    #[inline]
    pub(crate) fn insert(&mut self, object: u32) -> bool {
        let bit = 1_u64 << (object % 64);
        match self.words.get_mut(to_place(object / 64)) {
            Some(word) if to_place(object) < self.object_count && *word & bit == 0 => {
                *word |= bit;
                true
            }
            Some(_) | None => false,
        }
    }

    /// Returns whether `object` is in the set.
    #[inline]
    pub(crate) fn contains(&self, object: u32) -> bool {
        self.words.get(to_place(object / 64)).is_some_and(|word| word & (1 << (object % 64)) != 0)
    }

    /// Returns how many objects are in the set.
    pub(crate) fn count(&self) -> usize {
        self.words.iter().map(|word| to_place(word.count_ones())).sum()
    }

    /// Returns how many objects the snapshot has.
    pub(crate) const fn object_count(&self) -> usize {
        self.object_count
    }

    /// Returns the objects of the set in order.
    pub(crate) fn numbers(&self) -> impl Iterator<Item = u32> {
        self.words.iter().zip((0_u32..).step_by(64)).flat_map(|(word, first)| {
            let mut rest = *word;
            iter::from_fn(move || {
                let bit = (rest != 0).then(|| rest.trailing_zeros())?;
                rest &= rest.wrapping_sub(1);
                Some(first.saturating_add(bit))
            })
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/object_bits.rs"]
mod tests;
