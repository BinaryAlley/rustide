//! The [`HeapTypes`] type.

use std::collections::{HashMap, hash_map::Entry};

use rustide_heap_snapshot::{HeapSnapshotError, MAXIMUM_TYPE_COUNT, SnapshotPart, TypeNumber, push_into};
use rustide_process_diagnostics::{RuntimeTypeId, ToldType};

use crate::{HeapType, shown_program_name};

/// The types of a snapshot while it is read. Each gets the next number when it is first seen, with an object or with its name.
#[derive(Debug, Default)]
pub(crate) struct HeapTypes {
    /// The types by their numbers.
    types: Vec<HeapType>,
    /// The number of each type.
    numbers: HashMap<RuntimeTypeId, u32>,
    /// The type that was looked for last, because many objects of one type often follow each other.
    last: Option<(RuntimeTypeId, u32)>,
}

impl HeapTypes {
    /// Returns the number of the type `id`, which is new when it was not seen before.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::TooMany`] when there are more types than a snapshot may have, and [`HeapSnapshotError::OutOfMemory`] when there is too
    /// little memory for one more.
    pub(crate) fn number_of(&mut self, id: RuntimeTypeId) -> Result<u32, HeapSnapshotError> {
        if let Some((_, number)) = self.last.filter(|(last, _)| *last == id) {
            return Ok(number);
        }
        let number = match self.numbers.entry(id) {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let count = self.types.len();
                if count >= MAXIMUM_TYPE_COUNT {
                    let limit = u64::try_from(MAXIMUM_TYPE_COUNT).unwrap_or(u64::MAX);
                    return Err(HeapSnapshotError::TooMany { part: SnapshotPart::Types, limit, count: limit.saturating_add(1) });
                }
                push_into(&mut self.types, HeapType { id, name: None, is_array: false, is_delegate: false, has_finalizer: false })?;
                *entry.insert(u32::try_from(count).unwrap_or(u32::MAX))
            }
        };
        self.last = Some((id, number));
        Ok(number)
    }

    /// Takes in what the runtime tells of a type. What it tells last counts, but it does not take a name away.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::number_of`].
    pub(crate) fn tell(&mut self, told: &ToldType) -> Result<(), HeapSnapshotError> {
        let number = self.number_of(told.id)?;
        if let Some(known) = usize::try_from(number).ok().and_then(|place| self.types.get_mut(place)) {
            let name = Some(shown_program_name(&told.name)).filter(|name| !name.is_empty()).or_else(|| known.name.take());
            *known = HeapType { id: told.id, name, is_array: told.is_array, is_delegate: told.is_delegate, has_finalizer: told.has_finalizer };
        }
        Ok(())
    }

    /// Returns how many types there are.
    pub(crate) const fn count(&self) -> usize {
        self.types.len()
    }

    /// Returns the types by their numbers, and what finds the number of one.
    pub(crate) fn into_parts(self) -> (Vec<HeapType>, TypeNumbers) {
        (self.types, TypeNumbers(self.numbers))
    }
}

/// Finds the numbers of the types of a snapshot.
#[derive(Debug)]
pub(crate) struct TypeNumbers(HashMap<RuntimeTypeId, u32>);

impl TypeNumbers {
    /// Returns the number of the type `id`, when the snapshot has it.
    pub(crate) fn find(&self, id: RuntimeTypeId) -> Option<TypeNumber> {
        self.0.get(&id).copied().map(TypeNumber::new)
    }
}

#[cfg(test)]
#[path = "../tests/unit/heap_types.rs"]
mod tests;
