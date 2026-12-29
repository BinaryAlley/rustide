//! Unit tests for the conversions of numbers.

use crate::numbers::{bytes_number, megabytes_text};

/// Covers MEMPROF-021: sizes beyond four gigabytes are drawn as what they are.
#[test]
fn bytes_number_when_the_size_is_large_should_be_exact() {
    let numbers = [0, 1, u64::from(u32::MAX), 1 << 32, (1 << 50) + 3].map(bytes_number);
    assert_eq!(numbers, [0.0, 1.0, 4_294_967_295.0, 4_294_967_296.0, 1_125_899_906_842_627.0]);
}

/// Covers MEMPROF-022.
#[test]
fn megabytes_text_when_there_are_parts_of_a_megabyte_should_round_to_two_digits() {
    let texts = [0, 1_024 * 1_024 * 3 / 2, 1_024 * 1_024 - 1, 1_024 * 1_024 * 12_345].map(megabytes_text);
    assert_eq!(texts, ["0.00 MB", "1.50 MB", "1.00 MB", "12,345.00 MB"]);
}
