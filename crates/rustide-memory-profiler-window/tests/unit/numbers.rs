//! Unit tests for the conversions of numbers.

use crate::numbers::{bytes_number, exact_size_text, megabytes_text, signed_text, size_text};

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

/// Covers MEMPROF-008: each size has the unit that fits, and what is rounded up to the next unit is written in that one.
#[test]
fn size_text_when_sizes_differ_should_use_the_unit_that_fits() {
    // Arrange
    let (kilobyte, megabyte, gigabyte) = (1_u64 << 10, 1_u64 << 20, 1_u64 << 30);
    let cases = [
        ("nothing", 0, "0 bytes"),
        ("one byte", 1, "1 byte"),
        ("the most bytes", kilobyte - 1, "1,023 bytes"),
        ("the smallest kilobyte", kilobyte, "1.0 KB"),
        ("a part of a kilobyte", kilobyte * 3 / 2, "1.5 KB"),
        ("the most kilobytes", megabyte - 100, "1,023.9 KB"),
        ("rounded up to a megabyte", megabyte - 1, "1.00 MB"),
        ("megabytes", megabyte * 26, "26.00 MB"),
        ("rounded up to a gigabyte", gigabyte - 1, "1.00 GB"),
        ("gigabytes", gigabyte * 5 / 4, "1.25 GB"),
        ("the largest number", u64::MAX, "17,179,869,184.00 GB"),
    ];

    for (case, bytes, expected) in cases {
        // Act
        let text = size_text(bytes);

        // Assert
        assert_eq!(text, expected, "case: {case}");
    }
}

/// Covers MEMPROF-008.
#[test]
fn exact_size_text_when_called_should_have_every_digit() {
    let texts = [0, 1, 26_003_998].map(exact_size_text);
    assert_eq!(texts, ["0 bytes", "1 byte", "26,003,998 bytes"]);
}

/// Covers MEMPROF-041.
#[test]
fn signed_text_when_called_should_put_the_sign_in_front() {
    let texts = [-3, 0, 3].map(|difference| signed_text(difference, "3.0 KB"));
    assert_eq!(texts, ["-3.0 KB", "3.0 KB", "+3.0 KB"]);
}
