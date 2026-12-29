//! The [`RowPlaces`] type.

use std::ops::Range;

/// Where the rows of the list stand, whose heights differ, so that only those in view have to be drawn.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct RowPlaces {
    /// The lower edge of each row.
    ends: Vec<f32>,
    /// The upper edge of the first row.
    start: f32,
}

impl RowPlaces {
    /// Returns the places of rows with the heights `heights` below a room of the height `start`.
    pub(crate) fn new(start: f32, heights: impl IntoIterator<Item = f32>) -> Self {
        let mut end = start;
        let ends = heights
            .into_iter()
            .map(|height| {
                end += height;
                end
            })
            .collect();
        Self { ends, start }
    }

    /// Returns the height of all rows with the room above them.
    pub(crate) fn height(&self) -> f32 {
        self.ends.last().copied().unwrap_or(self.start)
    }

    /// Returns the upper and the lower edge of the row `row`, or `None` when there is none.
    pub(crate) fn edges(&self, row: usize) -> Option<(f32, f32)> {
        let end = *self.ends.get(row)?;
        let start = row.checked_sub(1).and_then(|before| self.ends.get(before)).copied().unwrap_or(self.start);
        Some((start, end))
    }

    /// Returns the rows of which something is between `top` and `bottom`, at most `most`.
    pub(crate) fn between(&self, top: f32, bottom: f32, most: usize) -> Range<usize> {
        let first = self.ends.partition_point(|end| *end <= top);
        let count = self.ends.iter().skip(first).take(most).take_while(|end| **end < bottom).count();
        // The row that goes on below the lower edge is in view too, as long as it begins above that edge.
        let is_next_in_view = count < most && self.edges(first.saturating_add(count)).is_some_and(|(start, _)| start < bottom);
        first..first.saturating_add(count).saturating_add(usize::from(is_next_in_view))
    }
}

#[cfg(test)]
#[path = "../tests/unit/row_places.rs"]
mod tests;
