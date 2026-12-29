//! Conversions between the numbers of a heap snapshot, places in memory and what a person reads.

use std::cmp::Ordering;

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

/// Returns `bytes` as a person reads them, in the unit that fits: whole bytes, KB with one digit behind the point, or MB or GB with two (MEMPROF-008).
pub(crate) fn size_text(bytes: u64) -> String {
    let kilobyte_tenths = rounded_parts(bytes, 10, 10);
    if bytes < 1_024 {
        exact_size_text(bytes)
    } else if kilobyte_tenths < 10 * 1_024 {
        format!("{}.{} KB", group_digits(&(kilobyte_tenths / 10).to_string()), kilobyte_tenths % 10)
    } else if rounded_parts(bytes, 20, 100) < 100 * 1_024 {
        megabytes_text(bytes)
    } else {
        hundredths_text(rounded_parts(bytes, 30, 100), "GB")
    }
}

/// Returns the exact number of `bytes` as a person reads it, for the tooltip of a size and for state (MEMPROF-008).
pub(crate) fn exact_size_text(bytes: u64) -> String {
    let unit = if bytes == 1 { "byte" } else { "bytes" };
    format!("{} {unit}", group_digits(&bytes.to_string()))
}

/// Returns `bytes` in megabytes with two digits behind the point, as the graph shows all its sizes.
pub(crate) fn megabytes_text(bytes: u64) -> String {
    hundredths_text(rounded_parts(bytes, 20, 100), "MB")
}

/// Returns `amount`, the text of `difference` without its sign, with the sign in front of it.
pub(crate) fn signed_text(difference: i64, amount: &str) -> String {
    match difference.cmp(&0) {
        Ordering::Less => format!("-{amount}"),
        Ordering::Equal => amount.to_owned(),
        Ordering::Greater => format!("+{amount}"),
    }
}

/// Returns `part` as a share of `whole`.
pub(crate) fn share_of(part: u64, whole: u64) -> f32 {
    // Thousandths are enough for a bar.
    let thousandths = u128::from(part).saturating_mul(1000).checked_div(u128::from(whole)).unwrap_or_default();
    f32::from(u16::try_from(thousandths.min(1000)).unwrap_or_default()) / 1000.0
}

/// Returns `bytes` in the unit of 2^`exponent` bytes, counted in parts of which the unit has `part_count`, rounded to the nearest one.
fn rounded_parts(bytes: u64, exponent: u32, part_count: u128) -> u128 {
    (u128::from(bytes) * part_count + (1 << (exponent - 1))) >> exponent
}

/// Returns `hundredths` of `unit` with two digits behind the point.
fn hundredths_text(hundredths: u128, unit: &str) -> String {
    format!("{}.{:02} {unit}", group_digits(&(hundredths / 100).to_string()), hundredths % 100)
}

#[cfg(test)]
#[path = "../tests/unit/numbers.rs"]
mod tests;
