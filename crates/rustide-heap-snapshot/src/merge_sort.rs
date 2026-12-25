//! Sorting that shows its progress and can be canceled, which the sorting of the standard library cannot.

use std::mem;

use crate::{AnalysisProgress, HeapSnapshotError, analysis_progress::WorkMeter, memory_room::collected};

/// How many items are sorted in one go, which takes some milliseconds.
const RUN_LENGTH: usize = 1 << 17;

/// Returns `items` in order. It needs the memory of the items a second time, unless they are in order already.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled, and [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
pub(crate) fn merge_sort<Item: Copy + Ord>(mut items: Vec<Item>, progress: &AnalysisProgress) -> Result<Vec<Item>, HeapSnapshotError> {
    let round_count = usize::try_from(items.len().div_ceil(RUN_LENGTH).max(1).next_power_of_two().ilog2()).unwrap_or(0);
    let mut meter = progress.begin(items.len().saturating_mul(round_count.saturating_add(1)))?;
    if items.is_sorted() {
        meter.finish();
        return Ok(items);
    }
    for run in items.chunks_mut(RUN_LENGTH) {
        run.sort_unstable();
        meter.advance(run.len())?;
    }
    let mut run_length = RUN_LENGTH;
    let mut merged = if run_length < items.len() { collected(items.iter().copied(), items.len())? } else { Vec::new() };
    while run_length < items.len() {
        let pair_length = run_length.saturating_mul(2);
        for (pair, target) in items.chunks(pair_length).zip(merged.chunks_mut(pair_length)) {
            let (first, second) = pair.split_at_checked(run_length).unwrap_or((pair, &[]));
            merge(first, second, target, &mut meter)?;
        }
        mem::swap(&mut items, &mut merged);
        run_length = pair_length;
    }
    meter.finish();
    Ok(items)
}

/// Fills `target` with the items of `first` and `second`, which are each in order.
fn merge<'items, Item: Copy + Ord>(
    mut first: &'items [Item],
    mut second: &'items [Item],
    target: &mut [Item],
    meter: &mut WorkMeter<'_>,
) -> Result<(), HeapSnapshotError> {
    for slot in target {
        let is_from_first = match (first.first(), second.first()) {
            (Some(one), Some(other)) => one <= other,
            (one, _) => one.is_some(),
        };
        let source = if is_from_first { &mut first } else { &mut second };
        if let Some((item, rest)) = source.split_first() {
            *slot = *item;
            *source = rest;
        }
        meter.advance(1)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/merge_sort.rs"]
mod tests;
