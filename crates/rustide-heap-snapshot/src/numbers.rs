//! Reading and writing arrays by the 32-bit numbers of objects.
//!
//! What is read here was checked before, so that a number outside of its array cannot occur. If it did, it would read 0 and write nothing, but never panic.

/// Returns the entry of `values` for `number`.
#[inline]
pub(crate) fn read(values: &[u32], number: u32) -> u32 {
    values.get(to_place(number)).copied().unwrap_or(0)
}

/// Makes `value` the entry of `values` for `number`.
#[inline]
pub(crate) fn write(values: &mut [u32], number: u32, value: u32) {
    if let Some(entry) = values.get_mut(to_place(number)) {
        *entry = value;
    }
}

/// Returns `number` as a place in an array.
#[inline]
pub(crate) const fn to_place(number: u32) -> usize {
    number as usize
}

/// Returns `place` as a number. The limits on what a snapshot may have keep every place below the largest number.
#[inline]
pub(crate) fn to_number(place: usize) -> u32 {
    u32::try_from(place).unwrap_or(u32::MAX)
}

/// Returns `count` as a number of 64 bits.
#[inline]
pub(crate) fn to_count(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}
