//! The [`OrderedKeys`] type.

use std::sync::Arc;

use crate::numbers::{to_number, to_place};

/// The keys of the rows of a table in their order. A clone is the same keys, and finding a row takes longer only with the logarithm of their number, so that a
/// table can have millions of them (MEMPROF-130).
#[derive(Debug, Clone, Default)]
pub(crate) struct OrderedKeys {
    /// The keys from the first row on.
    keys: Arc<[u32]>,
    /// The places of the keys, sorted by the keys.
    by_key: Arc<[u32]>,
}

impl OrderedKeys {
    /// Creates the order `keys`, none of which is there twice. With many it takes long, so it belongs on a background thread then.
    pub(crate) fn new(keys: Vec<u32>) -> Self {
        let mut by_key: Vec<u32> = (0..to_number(keys.len())).collect();
        by_key.sort_unstable_by_key(|place| keys.get(to_place(*place)).copied());
        Self { keys: keys.into(), by_key: by_key.into() }
    }

    /// Returns how many there are.
    pub(crate) fn len(&self) -> usize {
        self.keys.len()
    }

    /// Returns the key at `place`, counted from 0.
    pub(crate) fn key_at(&self, place: usize) -> Option<u32> {
        self.keys.get(place).copied()
    }

    /// Returns the place of `key`, if it is there.
    pub(crate) fn place_of(&self, key: u32) -> Option<usize> {
        let found = self.by_key.binary_search_by_key(&Some(key), |place| self.key_at(to_place(*place))).ok()?;
        self.by_key.get(found).copied().map(to_place)
    }
}

#[cfg(test)]
#[path = "../tests/unit/ordered_keys.rs"]
mod tests;
