//! The [`OutputScroll`] type.

use crate::to_count;

/// Which part of an output is on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OutputScroll {
    /// The index of the first line.
    pub line: usize,
    /// How much of that line is above the screen, from 0 to less than 1.
    pub hidden_part: f32,
    /// The first column.
    pub column: usize,
}

impl OutputScroll {
    /// Returns the rows above the screen, with the part of the first visible one that is.
    pub fn rows_above(&self) -> f64 {
        f64::from(u32::try_from(self.line).unwrap_or(u32::MAX)) + f64::from(self.hidden_part)
    }

    /// Returns the scroll position with `rows` rows above the screen and the first column at the left.
    pub(crate) fn with_rows_above(rows: f64) -> Self {
        let line = to_count(rows);
        let rest = rows - f64::from(u32::try_from(line).unwrap_or(u32::MAX));
        // The part of one row needs no more digits than this, as no row is more than a few hundred pixels tall.
        #[expect(clippy::cast_possible_truncation, reason = "the value is between 0 and 1, so that it only loses digits nobody can see")]
        let hidden_part = rest.clamp(0.0, 1.0) as f32;
        Self { line, hidden_part, column: 0 }
    }
}
