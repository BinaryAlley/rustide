//! The [`SegmentLengths`] type.

use std::mem;

/// The lengths of the pieces that follow each other in a text. Changing one, and finding where one starts or which one is at an offset, takes a few steps
/// however many pieces there are, so that a key press in a text with thousands of them costs nothing (MERGEEDITOR-075).
#[derive(Debug, Clone)]
pub(crate) struct SegmentLengths {
    /// The length of each piece.
    lengths: Vec<usize>,
    /// Sums of neighboring lengths: the entry `index` has those of as many pieces up to it as the lowest set bit of `index + 1` says.
    sums: Vec<usize>,
}

impl SegmentLengths {
    /// Creates it for pieces of `lengths`.
    pub(crate) fn new(lengths: Vec<usize>) -> Self {
        let mut sums = lengths.clone();
        for index in 0..sums.len() {
            let sum = sums.get(index).copied().unwrap_or_default();
            if let Some(above) = sums.get_mut(next_sum(index)) {
                *above = above.saturating_add(sum);
            }
        }
        Self { lengths, sums }
    }

    /// Returns the length of the piece `index`, which is 0 when there is none.
    pub(crate) fn length(&self, index: usize) -> usize {
        self.lengths.get(index).copied().unwrap_or_default()
    }

    /// Returns where the piece `index` starts.
    pub(crate) fn start(&self, index: usize) -> usize {
        let mut counted = index.min(self.sums.len());
        let mut start = 0_usize;
        while let Some(sum) = counted.checked_sub(1).and_then(|last| self.sums.get(last)) {
            start = start.saturating_add(*sum);
            counted &= counted.saturating_sub(1);
        }
        start
    }

    /// Makes the piece `index` as long as `length`.
    pub(crate) fn set(&mut self, index: usize, length: usize) {
        let Some(known) = self.lengths.get_mut(index) else { return };
        let before = mem::replace(known, length);
        let mut entry = index;
        while let Some(sum) = self.sums.get_mut(entry) {
            *sum = sum.saturating_add(length).saturating_sub(before);
            entry = next_sum(entry);
        }
    }

    /// Returns the piece that has the character after `offset`. The end of the text belongs to the last piece that is not empty, or to the last one.
    pub(crate) fn at(&self, offset: usize) -> usize {
        let mut counted = 0_usize;
        let mut rest = offset;
        let mut step = self.sums.len().checked_ilog2().map_or(0, |bits| 1_usize << bits);
        while step > 0 {
            let end = counted.saturating_add(step);
            if let Some(sum) = end.checked_sub(1).and_then(|last| self.sums.get(last)).filter(|sum| **sum <= rest) {
                rest = rest.saturating_sub(*sum);
                counted = end;
            }
            step >>= 1;
        }
        if counted < self.lengths.len() {
            return counted;
        }
        self.lengths.iter().rposition(|length| *length > 0).unwrap_or_else(|| self.lengths.len().saturating_sub(1))
    }
}

/// Returns the next entry whose sum has the piece `index` in it.
const fn next_sum(index: usize) -> usize {
    index | index.saturating_add(1)
}

#[cfg(test)]
#[path = "../tests/unit/segment_lengths.rs"]
mod tests;
