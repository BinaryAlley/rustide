//! Counts of rows and columns as lengths, and back.

/// Returns `value` as a count: negative and not-a-number values give 0, and values too large give the largest count.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a float cast to an integer saturates, and negative and not-a-number values are handled before it"
)]
pub fn to_count(value: impl Into<f64>) -> usize {
    let value = value.into();
    if value.is_nan() || value <= 0.0 { 0 } else { value as usize }
}

/// Returns `count` as a float; counts of rows and columns stay far below where floats lose whole numbers.
#[expect(clippy::cast_precision_loss, reason = "row and column counts stay far below 2^24, where floats stop being exact")]
pub const fn to_float(count: usize) -> f32 {
    count as f32
}
