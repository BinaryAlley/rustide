//! The [`ObjectNumbering`] type.

use std::sync::Arc;

use crate::{
    AnalysisProgress, HeapSnapshotError, NumberGroupsBuffer, ObjectAddresses, ObjectNumber, SnapshotPart,
    analysis_progress::WorkMeter,
    heap_objects::check_object_count,
    memory_room::{collected, room_for},
    merge_sort::merge_sort,
    number_groups::check_reference_count,
    numbers::{to_number, to_place},
};

/// How many objects lie from one landmark to the next.
const OBJECTS_BETWEEN_LANDMARKS: usize = 256;

/// The numbers that the objects of a snapshot get, by the order of their addresses, when they arrived in another order (MEMPROF-120).
///
/// It puts what arrived with the objects into that order and finds the number of an address, so that references by address become references by number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectNumbering {
    /// The address of each object by its number.
    addresses: Arc<ObjectAddresses>,
    /// As which one each object arrived, by its number.
    arrivals: Vec<u32>,
    /// The address of one object in [`OBJECTS_BETWEEN_LANDMARKS`]. They are so few that they stay in the memory of the processor, where looking is fast.
    landmarks: Vec<u64>,
}

impl ObjectNumbering {
    /// Creates the numbers for objects with the addresses `arrived`, in the order of their arrival.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when an address is there twice, there are too many, there is too little memory, or `progress` is canceled.
    pub fn new(arrived: &[u64], progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        check_object_count(arrived.len())?;
        let sorted = merge_sort(collected(arrived.iter().copied().zip(0_u32..), arrived.len())?, progress)?;
        let mut meter = progress.begin(sorted.len())?;
        let (mut addresses, mut arrivals) = (room_for(sorted.len())?, room_for(sorted.len())?);
        for (place, (address, arrival)) in sorted.into_iter().enumerate() {
            if addresses.last() == Some(&address) {
                return Err(HeapSnapshotError::NotRising { part: SnapshotPart::Addresses, place });
            }
            addresses.push(address);
            arrivals.push(arrival);
            meter.advance(1)?;
        }
        meter.finish();
        let landmarks = collected(addresses.iter().copied().step_by(OBJECTS_BETWEEN_LANDMARKS), addresses.len().div_ceil(OBJECTS_BETWEEN_LANDMARKS))?;
        Ok(Self { addresses: Arc::new(ObjectAddresses::new(addresses)), arrivals, landmarks })
    }

    /// Returns the address of each object by its number.
    pub fn addresses(&self) -> &[u64] {
        self.addresses.as_slice()
    }

    /// Returns the same addresses for somebody who keeps them longer than the numbering, so that they are in memory only once.
    pub fn shared_addresses(&self) -> Arc<ObjectAddresses> {
        Arc::clone(&self.addresses)
    }

    /// Returns `values`, one for each object in the order of their arrival, in the order of the numbers.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there are not as many values as objects, there is too little memory, or `progress` is canceled.
    pub fn in_order<Value: Copy>(&self, values: &[Value], progress: &AnalysisProgress) -> Result<Vec<Value>, HeapSnapshotError> {
        if values.len() != self.arrivals.len() {
            return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Addresses, expected: self.arrivals.len(), actual: values.len() });
        }
        let mut meter = progress.begin(values.len())?;
        let mut ordered = room_for(values.len())?;
        for arrival in &self.arrivals {
            ordered.extend(values.get(to_place(*arrival)).copied());
            meter.advance(1)?;
        }
        meter.finish();
        Ok(ordered)
    }

    /// Returns the object that begins at `address`.
    #[inline]
    pub fn object_at(&self, address: u64) -> Option<ObjectNumber> {
        let start = self.landmarks.partition_point(|landmark| *landmark <= address).checked_sub(1)?.saturating_mul(OBJECTS_BETWEEN_LANDMARKS);
        let end = start.saturating_add(OBJECTS_BETWEEN_LANDMARKS).min(self.arrivals.len());
        let place = self.addresses().get(start..end)?.binary_search(&address).ok()?;
        Some(ObjectNumber::new(to_number(start.saturating_add(place))))
    }

    /// Returns the references of each object by its number.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when the counts do not fit to the objects or to the targets, there are too many references or too little memory, or
    /// `progress` is canceled.
    pub fn references(&self, arrived: &ArrivedReferences<'_>, progress: &AnalysisProgress) -> Result<ResolvedReferences, HeapSnapshotError> {
        let (part, count) = (SnapshotPart::References, self.arrivals.len());
        if arrived.counts.len() != count {
            return Err(HeapSnapshotError::LengthMismatch { part, expected: count, actual: arrived.counts.len() });
        }
        let most_references = arrived.targets.len().saturating_add(arrived.pairs.len());
        check_reference_count(most_references)?;
        let (pairs, mut unknown_address_count) = self.resolved_pairs(arrived.pairs, progress)?;
        let mut meter = progress.begin(count.saturating_mul(2).saturating_add(arrived.targets.len()))?;
        let starts = arrived_starts(arrived, &mut meter)?;
        let mut pairs = pairs.into_iter().peekable();
        let (mut reference_starts, mut members) = (room_for(count.saturating_add(1))?, room_for(most_references)?);
        reference_starts.push(0);
        for (arrival, number) in self.arrivals.iter().zip(0_u32..) {
            let place = to_place(*arrival);
            let range = starts.get(place).zip(starts.get(place.saturating_add(1))).map(|(start, end)| to_place(*start)..to_place(*end));
            for target in range.and_then(|range| arrived.targets.get(range)).unwrap_or_default() {
                match self.object_at(*target) {
                    Some(object) => members.push(object.get()),
                    None => unknown_address_count = unknown_address_count.saturating_add(1),
                }
                meter.advance(1)?;
            }
            while let Some((_, value)) = pairs.next_if(|(key, _)| *key == number) {
                members.push(value);
            }
            reference_starts.push(to_number(members.len()));
            meter.advance(1)?;
        }
        meter.finish();
        let references = NumberGroupsBuffer { starts: reference_starts.into(), members: members.into() };
        Ok(ResolvedReferences { references, unknown_address_count })
    }

    /// Returns the numbers of the objects in `pairs`, in the order of the keys, and how many of the pairs have an address that is no object.
    fn resolved_pairs(&self, pairs: &[(u64, u64)], progress: &AnalysisProgress) -> Result<(Vec<(u32, u32)>, u64), HeapSnapshotError> {
        let mut meter = progress.begin(pairs.len())?;
        let (mut resolved, mut unknown_count) = (room_for(pairs.len())?, 0_u64);
        for (key, value) in pairs {
            match self.object_at(*key).zip(self.object_at(*value)) {
                Some((holder, held)) => resolved.push((holder.get(), held.get())),
                None => unknown_count = unknown_count.saturating_add(1),
            }
            meter.advance(1)?;
        }
        meter.finish();
        Ok((merge_sort(resolved, progress)?, unknown_count))
    }
}

/// The references as the runtime tells them, in the order in which the objects arrived.
#[derive(Debug, Clone, Copy)]
pub struct ArrivedReferences<'arrival> {
    /// How many references each object has.
    pub counts: &'arrival [u32],
    /// The addresses that they lead to, those of one object behind those of the other.
    pub targets: &'arrival [u64],
    /// The addresses of the keys and values of weak tables. Each key holds its value, as if it had one more reference (MEMPROF-058).
    pub pairs: &'arrival [(u64, u64)],
}

/// The references by the numbers of the objects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedReferences {
    /// The objects that each object refers to.
    pub references: NumberGroupsBuffer,
    /// How many references and pairs were left out, because one of their addresses is not that of an object.
    pub unknown_address_count: u64,
}

/// Returns where the targets of each arrived object start, and at last where those of the last one end.
fn arrived_starts(arrived: &ArrivedReferences<'_>, meter: &mut WorkMeter<'_>) -> Result<Vec<u32>, HeapSnapshotError> {
    let mut starts = room_for(arrived.counts.len().saturating_add(1))?;
    let mut total = 0_usize;
    starts.push(0);
    for count in arrived.counts {
        total = total.saturating_add(to_place(*count));
        starts.push(to_number(total));
        meter.advance(1)?;
    }
    if total != arrived.targets.len() {
        return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::References, expected: total, actual: arrived.targets.len() });
    }
    Ok(starts)
}

#[cfg(test)]
#[path = "../tests/unit/object_numbering.rs"]
mod tests;
