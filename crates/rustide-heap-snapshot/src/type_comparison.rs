//! The [`TypeComparison`] type.

use std::{cmp::Reverse, collections::HashMap, hash::Hash};

use crate::{
    AnalysisProgress, HeapSnapshotError, SnapshotPart, TypeNumber, TypeTotal,
    memory_room::{collected, filled, refused, room_for},
    merge_sort::merge_sort,
    numbers::{to_number, to_place},
};

/// How one type has changed from an older snapshot to a newer one: a row of the comparison (MEMPROF-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeComparison {
    /// The number of the type in the older snapshot, or `None` when that has no such type.
    pub type_before: Option<TypeNumber>,
    /// The number of the type in the newer snapshot, or `None` when that has no such type.
    pub type_after: Option<TypeNumber>,
    /// Its objects and bytes in the older snapshot.
    pub before: TypeTotal,
    /// Its objects and bytes in the newer snapshot.
    pub after: TypeTotal,
}

impl TypeComparison {
    /// Compares two snapshots by type, with the largest growth in bytes on top; then come more objects, and then the order of the types.
    ///
    /// Each snapshot is a key and a total for each of its types. Types with equal keys are the same: within one session the key can be the number by which the
    /// runtime knows the type, for others its name with the assembly (MEMPROF-045). When several types of a snapshot have the same key, the first of one goes
    /// with the first of the other, and so on. Types without objects in both are left out.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when a snapshot has not as many keys as totals, there is too little memory, or `progress` is canceled.
    pub fn compare<Key: Eq + Hash>(
        before: (&[Key], &[TypeTotal]),
        after: (&[Key], &[TypeTotal]),
        progress: &AnalysisProgress,
    ) -> Result<Vec<Self>, HeapSnapshotError> {
        for (keys, totals) in [before, after] {
            if keys.len() != totals.len() {
                return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Types, expected: totals.len(), actual: keys.len() });
            }
        }
        let rows = Self::paired(before, after, progress)?;
        let order = rows.iter().zip(0_u32..).map(|(row, place)| (Reverse(row.byte_difference()), Reverse(row.object_difference()), place));
        let sorted = merge_sort(collected(order, rows.len())?, progress)?;
        collected(sorted.into_iter().filter_map(|(_, _, place)| rows.get(to_place(place)).copied()), rows.len())
    }

    /// Returns by how many objects the type has grown, or shrunk when it is negative.
    pub fn object_difference(&self) -> i64 {
        difference(self.before.object_count, self.after.object_count)
    }

    /// Returns by how many bytes the objects of the type have grown, or shrunk when it is negative.
    pub fn byte_difference(&self) -> i64 {
        difference(self.before.bytes, self.after.bytes)
    }

    /// Returns a row for each type of either snapshot that has objects, those of the older one first.
    fn paired<Key: Eq + Hash>(
        before: (&[Key], &[TypeTotal]),
        after: (&[Key], &[TypeTotal]),
        progress: &AnalysisProgress,
    ) -> Result<Vec<Self>, HeapSnapshotError> {
        let mut meter = progress.begin(before.0.len().saturating_mul(2).saturating_add(after.0.len()))?;
        // At most, when no type is in both.
        let mut rows: Vec<Self> = room_for(before.0.len().saturating_add(after.0.len()))?;
        for (total, number) in before.1.iter().zip(0_u32..) {
            rows.push(Self { type_before: Some(TypeNumber::new(number)), type_after: None, before: *total, after: TypeTotal::default() });
            meter.advance(1)?;
        }
        // For each key the first type of the older snapshot that has no partner yet, and for each of these types the next with the same key.
        let mut first_with_key: HashMap<&Key, u32> = HashMap::new();
        first_with_key.try_reserve(before.0.len()).map_err(|_| refused::<(&Key, u32)>(before.0.len()))?;
        let mut next_with_key = filled(None, before.0.len())?;
        for (place, (key, next)) in before.0.iter().zip(&mut next_with_key).enumerate().rev() {
            *next = first_with_key.insert(key, to_number(place));
            meter.advance(1)?;
        }
        for ((key, total), number) in after.0.iter().zip(after.1).zip(0_u32..) {
            let type_after = Some(TypeNumber::new(number));
            let partner = first_with_key.get(key).copied().map(to_place);
            if let Some((place, row)) = partner.and_then(|place| Some((place, rows.get_mut(place)?))) {
                (row.type_after, row.after) = (type_after, *total);
                match next_with_key.get(place).copied().flatten() {
                    Some(next) => first_with_key.insert(key, next),
                    None => first_with_key.remove(key),
                };
            } else {
                rows.push(Self { type_before: None, type_after, before: TypeTotal::default(), after: *total });
            }
            meter.advance(1)?;
        }
        rows.retain(|row| row.before.object_count > 0 || row.after.object_count > 0);
        meter.finish();
        Ok(rows)
    }
}

/// Returns `after` less `before`. The limit on the size of a snapshot keeps it far inside of its range.
fn difference(before: u64, after: u64) -> i64 {
    let distance = i64::try_from(after.abs_diff(before)).unwrap_or(i64::MAX);
    if after >= before { distance } else { distance.saturating_neg() }
}

#[cfg(test)]
#[path = "../tests/unit/type_comparison.rs"]
mod tests;
