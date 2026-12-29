//! Conversions between the numbers of a heap snapshot, places in memory and what a person reads.

use rustide_user_interface::group_digits;

/// Returns the place that `number` stands for. A number that memory has no place for stands behind every list.
pub(crate) fn to_place(number: u32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}

/// Returns the number of the row at `place`. A snapshot has fewer objects than there are numbers.
pub(crate) fn to_number(place: usize) -> u32 {
    u32::try_from(place).unwrap_or(u32::MAX)
}

/// Returns `count` as a number of 64 bits.
pub(crate) fn to_count(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Returns `bytes` as a number to calculate with. Up to 2^53 it is exact.
pub(crate) fn bytes_number(bytes: u64) -> f64 {
    let high = u32::try_from(bytes >> 32).unwrap_or(u32::MAX);
    let low = u32::try_from(bytes & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    f64::from(high).mul_add(4_294_967_296.0, f64::from(low))
}

/// Returns `bytes` in megabytes with two digits behind the point, as a person reads them.
pub(crate) fn megabytes_text(bytes: u64) -> String {
    let hundredths = (u128::from(bytes) * 100 + (1 << 19)) >> 20;
    format!("{}.{:02} MB", group_digits(&(hundredths / 100).to_string()), hundredths % 100)
}

/// Returns `part` as a share of `whole`.
pub(crate) fn share_of(part: u64, whole: u64) -> f32 {
    // Thousandths are enough for a bar.
    let thousandths = u128::from(part).saturating_mul(1000).checked_div(u128::from(whole)).unwrap_or_default();
    f32::from(u16::try_from(thousandths.min(1000)).unwrap_or_default()) / 1000.0
}

#[cfg(test)]
#[path = "../tests/unit/numbers.rs"]
mod tests;
