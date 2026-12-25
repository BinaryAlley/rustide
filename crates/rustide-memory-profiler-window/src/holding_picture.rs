//! The [`HoldingPicture`] type and what it consists of.

use std::ops::Range;

use rustide_editor::{to_count, to_float};

use crate::holding_box::{HoldingBox, HoldingStretch};

/// How many boxes of a long stretch are shown at each of its ends at first.
const END_COUNT: usize = 20;

/// How many more are shown with each click on the row between them, so that a path through millions of objects cannot stop the window.
pub(crate) const OPENED_AT_ONCE: usize = 1_000;

/// Which boxes of a stretch are shown: all, or its two ends with a row between them that stands for the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StretchParts {
    /// How many objects it has.
    pub(crate) object_count: usize,
    /// How many of them are not shown.
    pub(crate) left_out: usize,
    /// How many are shown before those.
    first_count: usize,
}

/// How large the parts of the drawing are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PictureSizes {
    /// How wide a box is.
    pub(crate) box_width: f32,
    /// How tall a box is, and the line with the number of ways.
    pub(crate) box_height: f32,
    /// How far the boxes are apart, in both directions.
    pub(crate) gap: f32,
}

/// One thing that stands in a column of the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PictureItem {
    /// An object.
    Object(HoldingBox),
    /// The row in place of this many objects of a stretch.
    LeftOut(HoldingStretch, usize),
    /// The root at the end of the way at this place.
    Root(usize),
}

/// Something in the drawing, and where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlacedItem {
    /// What it is.
    pub(crate) item: PictureItem,
    /// Its left edge.
    pub(crate) left: f32,
    /// Its top edge.
    pub(crate) top: f32,
    /// Whether an arrow leads from it to what stands above it in the same column. The first of a way has the line that all ways share instead.
    pub(crate) has_arrow: bool,
}

/// Where everything is in the drawing of What Holds It: the stretch that all paths share at the top, the line with the number of ways, and the ways side by
/// side (MEMPROF-056). It is worked out from the numbers of the objects alone, so that a long path costs nothing.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HoldingPicture {
    /// The shared stretch.
    shared: StretchParts,
    /// The ways.
    ways: Vec<StretchParts>,
    /// How large everything is.
    sizes: PictureSizes,
}

impl StretchParts {
    /// Returns the parts of a stretch of `object_count` objects, of which `opened_count` more than at first were asked for.
    pub(crate) const fn new(object_count: usize, opened_count: usize) -> Self {
        let left_out = object_count.saturating_sub(END_COUNT * 2).saturating_sub(opened_count);
        Self { object_count, left_out, first_count: END_COUNT.saturating_add(opened_count) }
    }

    /// Returns how many rows it has in the drawing.
    fn row_count(&self) -> usize {
        self.object_count.saturating_sub(self.left_out).saturating_add(usize::from(self.left_out > 0))
    }

    /// Returns what the row at `row` of `stretch` is, which has these parts.
    const fn item(&self, stretch: HoldingStretch, row: usize) -> PictureItem {
        let place = if self.left_out == 0 || row < self.first_count {
            row
        } else if row == self.first_count {
            return PictureItem::LeftOut(stretch, self.left_out);
        } else {
            row.saturating_add(self.left_out).saturating_sub(1)
        };
        PictureItem::Object(HoldingBox { stretch, place })
    }
}

impl HoldingPicture {
    /// Creates the drawing of the stretch `shared` and the `ways` from its end.
    pub(crate) const fn new(shared: StretchParts, ways: Vec<StretchParts>, sizes: PictureSizes) -> Self {
        Self { shared, ways, sizes }
    }

    /// Returns how far the top edges of two rows are apart.
    const fn step(&self) -> f32 {
        self.sizes.box_height + self.sizes.gap
    }

    /// Returns the left edge of the way at `place`.
    const fn way_left(&self, place: usize) -> f32 {
        to_float(place) * (self.sizes.box_width + self.sizes.gap)
    }

    /// Returns how wide it is.
    pub(crate) fn width(&self) -> f32 {
        self.way_left(self.ways.len().saturating_sub(1)) + self.sizes.box_width
    }

    /// Returns how tall it is.
    pub(crate) fn height(&self) -> f32 {
        let below = self.ways.iter().map(|way| to_float(way.row_count().saturating_add(1)) * self.step()).fold(0.0, f32::max);
        if self.ways.is_empty() { self.shared_bottom() } else { self.ways_top() + below - self.sizes.gap }
    }

    /// Returns the left edge of the shared stretch, which stands over the middle of the ways.
    pub(crate) fn shared_left(&self) -> f32 {
        (self.width() - self.sizes.box_width) / 2.0
    }

    /// Returns the bottom edge of the shared stretch.
    pub(crate) fn shared_bottom(&self) -> f32 {
        to_float(self.shared.row_count()) * self.step() - self.sizes.gap
    }

    /// Returns how far down the line is from which all ways lead to the shared stretch.
    pub(crate) fn branch_top(&self) -> f32 {
        self.shared_bottom() + self.step()
    }

    /// Returns the top edge of the ways.
    pub(crate) fn ways_top(&self) -> f32 {
        self.branch_top() + self.sizes.gap
    }

    /// Returns the middles of the ways from left to right.
    pub(crate) fn way_middles(&self) -> impl Iterator<Item = f32> {
        (0..self.ways.len()).map(|place| self.way_left(place) + self.sizes.box_width / 2.0)
    }

    /// Returns what is at least partly between the heights `visible`, with the arrows that lead to it.
    pub(crate) fn items_in(&self, visible: &Range<f32>) -> Vec<PlacedItem> {
        let shared = self.rows_in(self.shared.row_count(), 0.0, visible).map(|(row, top)| {
            let item = self.shared.item(HoldingStretch::Shared, row);
            PlacedItem { item, left: self.shared_left(), top, has_arrow: row > 0 }
        });
        let ways = self.ways.iter().enumerate().flat_map(|(place, way)| {
            let row_count = way.row_count();
            self.rows_in(row_count.saturating_add(1), self.ways_top(), visible).map(move |(row, top)| {
                let item = if row == row_count { PictureItem::Root(place) } else { way.item(HoldingStretch::Way(place), row) };
                PlacedItem { item, left: self.way_left(place), top, has_arrow: row > 0 }
            })
        });
        shared.chain(ways).collect()
    }

    /// Returns those of `row_count` rows from the height `start` on that are at least partly in `visible`, each with its top edge.
    fn rows_in(&self, row_count: usize, start: f32, visible: &Range<f32>) -> impl Iterator<Item = (usize, f32)> + use<> {
        let step = self.step();
        let first = to_count((visible.start - start) / step);
        let end = to_count((visible.end - start) / step).saturating_add(1).min(row_count);
        let is_above = visible.end < start;
        (first..end).filter(move |_| !is_above).map(move |row| (row, start + to_float(row) * step))
    }
}

#[cfg(test)]
#[path = "../tests/unit/holding_picture.rs"]
mod tests;
