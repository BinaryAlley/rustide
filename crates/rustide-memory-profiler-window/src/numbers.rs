//! Conversions between the numbers of a heap snapshot and places in memory.

/// Returns the place that `number` stands for. A number that memory has no place for stands behind every list.
pub(crate) fn to_place(number: u32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}

/// Returns the number of the row at `place`. A snapshot has fewer objects than there are numbers.
pub(crate) fn to_number(place: usize) -> u32 {
    u32::try_from(place).unwrap_or(u32::MAX)
}

/// Returns `part` as a share of `whole`.
pub(crate) fn share_of(part: u64, whole: u64) -> f32 {
    // Thousandths are enough for a bar.
    let thousandths = u128::from(part).saturating_mul(1000).checked_div(u128::from(whole)).unwrap_or_default();
    f32::from(u16::try_from(thousandths.min(1000)).unwrap_or_default()) / 1000.0
}
