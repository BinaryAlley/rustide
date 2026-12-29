//! The [`GenerationFill`] and [`FillSlice`] types.

use crate::{
    AnalysisProgress, HeapGeneration, HeapObjects, HeapSnapshotError, HeapStretch, HeapStretches, ObjectNumber, ObjectSet, TypeTotal,
    memory_room::filled,
    numbers::{to_number, to_place},
};

/// How many slices the bar of a part of the heap has: about as many as a screen can show (MEMPROF-068).
const SLICE_COUNT: u64 = 512;

/// The smallest gap between two objects that counts as free. What is smaller only fills up to the next address at which an object can begin.
const SMALLEST_FREE_PIECE: u64 = 24;

/// How full one part of the heap is (MEMPROF-068, MEMPROF-077).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationFill {
    /// The part.
    pub generation: HeapGeneration,
    /// How many stretches of addresses it has.
    pub stretch_count: usize,
    /// How many bytes these have.
    pub total_bytes: u64,
    /// The objects in it, those that cannot move included.
    pub used: TypeTotal,
    /// Those of them that cannot move.
    pub pinned: TypeTotal,
    /// Into how many pieces the free memory is split.
    pub free_piece_count: u64,
    /// How large the largest of them is.
    pub largest_free_piece: u64,
    /// What is in the stretches, one behind the other, cut into slices of the same length.
    pub slices: Vec<FillSlice>,
}

/// What is in a slice of a part of the heap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FillSlice {
    /// How many bytes objects have that can move.
    pub used: u64,
    /// How many bytes objects have that cannot.
    pub pinned: u64,
    /// How many bytes nothing has.
    pub free: u64,
}

impl GenerationFill {
    /// Works out how full each part of the heap is that has a stretch in `stretches` or an object of `objects`. `pinned` are the objects that cannot move.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled, and [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn work_out(
        objects: &HeapObjects<'_>,
        stretches: &HeapStretches,
        pinned: &ObjectSet<'_>,
        progress: &AnalysisProgress,
    ) -> Result<Vec<Self>, HeapSnapshotError> {
        let count = objects.object_count();
        let mut meter = progress.begin(count)?;
        let unmoving = pinned.as_bits(count)?;
        let mut fills = Vec::new();
        for generation in HeapGeneration::ALL {
            fills.push(Self::empty(generation, stretches)?);
        }
        // Where each stretch begins in the bar of its part.
        let mut bar_starts = Vec::new();
        let mut lengths = [0_u64; HeapGeneration::ALL.len()];
        for stretch in stretches.as_slice() {
            if let Some(length) = lengths.get_mut(stretch.generation.place()) {
                bar_starts.push(*length);
                *length = length.saturating_add(stretch.length);
            }
        }
        // The stretch of the present object, and up to where it has objects.
        let mut present: Option<(usize, u64)> = None;
        for object in (0..to_number(count)).map(ObjectNumber::new) {
            meter.advance(1)?;
            let Some(address) = objects.address_of(object) else { continue };
            let (size, is_pinned) = (objects.size_of(object), unmoving.contains(object.get()));
            let place = stretches.place_of(address);
            let stretch = place.and_then(|found| stretches.as_slice().get(found));
            let generation = stretch.map_or(HeapGeneration::Other, |found| found.generation);
            if present.map(|(before, _)| before) != place {
                close_stretch(&mut fills, stretches, present);
                present = place.zip(stretch.map(|found| found.start));
            }
            let Some(fill) = fills.get_mut(generation.place()) else { continue };
            fill.count(size, is_pinned);
            if let (Some(found), Some((stretch_place, end))) = (stretch, present) {
                fill.note_gap(address.saturating_sub(end));
                let offset = bar_starts.get(stretch_place).copied().unwrap_or_default().saturating_add(address.saturating_sub(found.start));
                let length = size.min(end_of(found).saturating_sub(address));
                fill.draw(offset, length, is_pinned);
                present = Some((stretch_place, end.max(address.saturating_add(size))));
            }
        }
        close_stretch(&mut fills, stretches, present);
        let touched = fills.iter_mut().filter(|fill| fill.total_bytes > 0 || fill.used.object_count > 0);
        let known = touched.map(|fill| {
            fill.fill_up();
            fill.clone()
        });
        let known = known.collect();
        meter.finish();
        Ok(known)
    }

    /// Returns how many bytes no object has.
    pub const fn free_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.used.bytes)
    }

    /// Returns the part `generation` of `stretches` without any object.
    fn empty(generation: HeapGeneration, stretches: &HeapStretches) -> Result<Self, HeapSnapshotError> {
        let own = || stretches.as_slice().iter().filter(|stretch| stretch.generation == generation);
        let total_bytes = own().fold(0_u64, |sum, stretch| sum.saturating_add(stretch.length));
        let slice_count = to_place(u32::try_from(total_bytes.min(SLICE_COUNT)).unwrap_or(0));
        Ok(Self {
            generation,
            stretch_count: own().count(),
            total_bytes,
            used: TypeTotal::default(),
            pinned: TypeTotal::default(),
            free_piece_count: 0,
            largest_free_piece: 0,
            slices: filled(FillSlice::default(), slice_count)?,
        })
    }

    /// Returns how many bytes each slice has but the last one, which can have fewer.
    fn slice_length(&self) -> u64 {
        self.total_bytes.div_ceil(SLICE_COUNT).max(1)
    }

    /// Counts an object of `size` bytes.
    const fn count(&mut self, size: u64, is_pinned: bool) {
        self.used = TypeTotal { object_count: self.used.object_count.saturating_add(1), bytes: self.used.bytes.saturating_add(size) };
        if is_pinned {
            self.pinned = TypeTotal { object_count: self.pinned.object_count.saturating_add(1), bytes: self.pinned.bytes.saturating_add(size) };
        }
    }

    /// Takes note of `length` bytes without an object.
    fn note_gap(&mut self, length: u64) {
        if length >= SMALLEST_FREE_PIECE {
            self.free_piece_count = self.free_piece_count.saturating_add(1);
            self.largest_free_piece = self.largest_free_piece.max(length);
        }
    }

    /// Puts `length` bytes of an object from `offset` on into the slices that they are in.
    fn draw(&mut self, offset: u64, length: u64, is_pinned: bool) {
        let slice_length = self.slice_length();
        let (mut place, end) = (offset, offset.saturating_add(length));
        while place < end {
            let number = place.checked_div(slice_length).unwrap_or_default();
            let slice_end = number.saturating_add(1).saturating_mul(slice_length).min(end);
            let Some(slice) = usize::try_from(number).ok().and_then(|found| self.slices.get_mut(found)) else { return };
            let part = slice_end.saturating_sub(place);
            let bytes = if is_pinned { &mut slice.pinned } else { &mut slice.used };
            *bytes = bytes.saturating_add(part);
            place = slice_end;
        }
    }

    /// Counts what is left of each slice as free. Slices behind the last byte are dropped.
    fn fill_up(&mut self) {
        let length = self.slice_length();
        let mut rest = self.total_bytes;
        for slice in &mut self.slices {
            let own = length.min(rest);
            rest = rest.saturating_sub(own);
            slice.free = own.saturating_sub(slice.used.saturating_add(slice.pinned));
        }
        self.slices.retain(|slice| *slice != FillSlice::default());
    }
}

/// Returns the first address behind `stretch`.
const fn end_of(stretch: &HeapStretch) -> u64 {
    stretch.start.saturating_add(stretch.length)
}

/// Takes note of what is free at the end of the stretch `present`, which has objects up to the address beside it.
fn close_stretch(fills: &mut [GenerationFill], stretches: &HeapStretches, present: Option<(usize, u64)>) {
    let Some((stretch, end)) = present.and_then(|(place, end)| Some((stretches.as_slice().get(place)?, end))) else { return };
    if let Some(fill) = fills.get_mut(stretch.generation.place()) {
        fill.note_gap(end_of(stretch).saturating_sub(end));
    }
}

#[cfg(test)]
#[path = "../tests/unit/generation_fill.rs"]
mod tests;
