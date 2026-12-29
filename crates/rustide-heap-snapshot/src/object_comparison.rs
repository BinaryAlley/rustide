//! The [`ObjectComparison`], [`ObjectChange`] and [`ComparedObjects`] types.

use std::sync::Arc;

use crate::{
    AnalysisProgress, FollowedPlace, HeapObjects, HeapSnapshotError, MemoryTrail, ObjectBits, ObjectNumber, SnapshotPart, TypeComparison, TypeTotal,
    memory_room::filled,
    numbers::{to_number, to_place},
};

/// What has become of objects from an older snapshot to a newer one (MEMPROF-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectChange {
    /// They are in both.
    Surviving,
    /// They came after the older one.
    New,
    /// They are gone in the newer one.
    Dead,
}

/// How many objects have survived, are new and are dead, and how many bytes they have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ComparedObjects {
    /// Those in both snapshots.
    pub surviving: TypeTotal,
    /// Those that came after the older one.
    pub new: TypeTotal,
    /// Those that are gone in the newer one.
    pub dead: TypeTotal,
}

/// Which objects of two snapshots are the same (MEMPROF-043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectComparison {
    /// The numbers for each row of the comparison by type.
    rows: Vec<ComparedObjects>,
    /// The numbers of all types together.
    total: ComparedObjects,
    /// The objects of the older snapshot that are in the newer one.
    surviving_before: ObjectBits,
    /// The objects of the newer snapshot that are in the older one.
    surviving_after: ObjectBits,
}

impl ComparedObjects {
    /// Returns those that `change` names.
    pub const fn of(&self, change: ObjectChange) -> TypeTotal {
        match change {
            ObjectChange::Surviving => self.surviving,
            ObjectChange::New => self.new,
            ObjectChange::Dead => self.dead,
        }
    }

    /// Returns what a type with the totals of `row` has, of which `surviving` are in both snapshots.
    fn of_row(row: &TypeComparison, surviving: TypeTotal) -> Self {
        let less = |total: TypeTotal| TypeTotal {
            object_count: total.object_count.saturating_sub(surviving.object_count),
            bytes: total.bytes.saturating_sub(surviving.bytes),
        };
        Self { surviving, new: less(row.after), dead: less(row.before) }
    }
}

impl ObjectComparison {
    /// Finds out which objects of `before` are in `after` too, by the `trails` that lead from the one snapshot to the other through those between them. `rows`
    /// is the comparison of both by type.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Contradiction`] when a survivor is not where an object of the same type and size begins, so that something about the
    /// collections is not known. Returns [`HeapSnapshotError::Canceled`] and [`HeapSnapshotError::OutOfMemory`] too.
    pub fn find(
        rows: &[TypeComparison],
        before: &HeapObjects<'_>,
        after: &HeapObjects<'_>,
        trails: &[Arc<MemoryTrail>],
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        let count = before.object_count();
        let mut meter = progress.begin(count)?;
        let mut row_of_type = filled(None, before.type_count())?;
        for (row, place) in rows.iter().zip(0_usize..) {
            if let Some(slot) = row.type_before.and_then(|number| row_of_type.get_mut(to_place(number.get()))) {
                *slot = Some(place);
            }
        }
        let mut surviving = filled(TypeTotal::default(), rows.len())?;
        let (mut surviving_before, mut surviving_after) = (ObjectBits::new(count)?, ObjectBits::new(after.object_count())?);
        for object in (0..to_number(count)).map(ObjectNumber::new) {
            meter.advance(1)?;
            let contradiction = HeapSnapshotError::Contradiction { part: SnapshotPart::Survivors, place: to_place(object.get()) };
            let (place, may_be_gone) = match before.address_of(object).map(|address| followed(address, trails)) {
                Some(Some(FollowedPlace::At(place))) => (place, false),
                Some(Some(FollowedPlace::Outside)) => (before.address_of(object).unwrap_or_default(), true),
                Some(Some(FollowedPlace::Freed)) => continue,
                Some(None) | None => return Err(contradiction),
            };
            let size = before.size_of(object);
            let row = before.type_of(object).and_then(|number| row_of_type.get(to_place(number.get())).copied().flatten());
            let type_after = row.and_then(|row| rows.get(row)).and_then(|row| row.type_after);
            let same = after.object_at(place).filter(|other| after.size_of(*other) == size && type_after.is_some() && after.type_of(*other) == type_after);
            let (Some(same), Some(total)) = (same, row.and_then(|row| surviving.get_mut(row))) else {
                // What no collection looks at can still go when the program unloads some of its code.
                if may_be_gone {
                    continue;
                }
                return Err(contradiction);
            };
            if !surviving_after.insert(same.get()) {
                return Err(contradiction);
            }
            surviving_before.insert(object.get());
            (total.object_count, total.bytes) = (total.object_count.saturating_add(1), total.bytes.saturating_add(size));
        }
        meter.finish();
        Self::with_survivors(rows, &surviving, (surviving_before, surviving_after))
    }

    /// Returns the numbers for the row at `place` of the comparison by type.
    pub fn row(&self, place: usize) -> Option<&ComparedObjects> {
        self.rows.get(place)
    }

    /// Returns the numbers of all types together.
    pub const fn total(&self) -> &ComparedObjects {
        &self.total
    }

    /// Returns the objects of the older snapshot that are in the newer one too.
    pub const fn surviving_before(&self) -> &ObjectBits {
        &self.surviving_before
    }

    /// Returns the objects of the newer snapshot that are in the older one too.
    pub const fn surviving_after(&self) -> &ObjectBits {
        &self.surviving_after
    }

    /// Creates the comparison in which `surviving` of the types of `rows` are in both snapshots, and these are the ones that `bits` name in each.
    fn with_survivors(
        rows: &[TypeComparison],
        surviving: &[TypeTotal],
        (surviving_before, surviving_after): (ObjectBits, ObjectBits),
    ) -> Result<Self, HeapSnapshotError> {
        let mut compared = filled(ComparedObjects::default(), rows.len())?;
        for (slot, (row, surviving)) in compared.iter_mut().zip(rows.iter().zip(surviving)) {
            *slot = ComparedObjects::of_row(row, *surviving);
        }
        let sum = |change| {
            let of_rows = compared.iter().map(|row: &ComparedObjects| row.of(change));
            of_rows.fold(TypeTotal::default(), |sum, total| TypeTotal {
                object_count: sum.object_count.saturating_add(total.object_count),
                bytes: sum.bytes.saturating_add(total.bytes),
            })
        };
        let total = ComparedObjects { surviving: sum(ObjectChange::Surviving), new: sum(ObjectChange::New), dead: sum(ObjectChange::Dead) };
        Ok(Self { rows: compared, total, surviving_before, surviving_after })
    }
}

/// Returns what has become of `address` after all `trails`, or `None` when they contradict each other about where the heap is.
fn followed(address: u64, trails: &[Arc<MemoryTrail>]) -> Option<FollowedPlace> {
    let mut present = None;
    for trail in trails {
        let here = match present {
            Some(FollowedPlace::At(place)) => place,
            Some(FollowedPlace::Outside) | None => address,
            Some(FollowedPlace::Freed) => break,
        };
        let next = trail.place_of(here);
        let was_outside = present.map(|place| place == FollowedPlace::Outside);
        if was_outside.is_some_and(|was_outside| was_outside != (next == FollowedPlace::Outside)) {
            return None;
        }
        present = Some(next);
    }
    present
}

#[cfg(test)]
#[path = "../tests/unit/object_comparison.rs"]
mod tests;
