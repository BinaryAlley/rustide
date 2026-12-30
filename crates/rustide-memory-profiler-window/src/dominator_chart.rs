//! The [`DominatorChart`], [`ChartPart`], [`ChartForm`], [`ChartShape`] and [`ChartSpot`] types.

use std::collections::HashMap;

use crate::ring_shape::{place_on_circle, ring_corners};

/// How many levels are drawn around the middle.
pub(crate) const LEVEL_COUNT: usize = 8;

/// How many colors the parts have, one after the other.
pub(crate) const COLOR_COUNT: usize = 5;

/// A whole circle in the unit in which the parts are measured.
const WHOLE: u32 = 1_000_000;

/// The smallest part that is drawn by itself: half a degree (MEMPROF-071).
const SMALLEST: u32 = WHOLE / 720;

/// How large the middle of the rings is, in widths of a ring.
const MIDDLE_SIZE: f32 = 1.5;

/// The dominators as they are drawn: what is in the middle, and each level around it (MEMPROF-071). It knows nothing of windows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DominatorChart {
    /// The parts, those of the innermost level first.
    parts: Vec<ChartPart>,
    /// Which color each row has that is drawn by itself.
    colors: HashMap<u32, usize>,
}

/// A part of a level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChartPart {
    /// The row of the tree that it stands for, or `None` for those together that are too small.
    pub(crate) row: Option<u32>,
    /// Its level, from 1 on.
    pub(crate) level: usize,
    /// How many bytes come before it in its level.
    offset: u64,
    /// Where it begins, in millionths of the circle.
    start: u32,
    /// Where it ends.
    end: u32,
    /// The place of its color. What is too small has none.
    pub(crate) color: Option<usize>,
}

/// How the levels are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ChartForm {
    /// As rings around the middle.
    #[default]
    Rings,
    /// As bars below each other.
    Bars,
}

/// What stands at a place of the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChartSpot {
    /// The middle, or the first bar.
    Middle,
    /// The part with this number.
    Part(usize),
}

/// How large the drawing is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ChartShape {
    /// The form.
    pub(crate) form: ChartForm,
    /// Its width.
    pub(crate) width: f32,
    /// Its height.
    pub(crate) height: f32,
    /// How high a bar is at most.
    pub(crate) bar_height: f32,
}

impl DominatorChart {
    /// Adds the parts of `rows` with their sizes, which are below `parent` or, without one, below the middle. The largest come first, and `whole` is the size
    /// of what is in the middle. Returns the parts that stand for a row.
    pub(crate) fn add_level(&mut self, parent: Option<ChartPart>, rows: &[(u32, u64)], whole: u64) -> Vec<ChartPart> {
        let below = rows.iter().fold(0_u64, |sum, (_, size)| sum.saturating_add(*size));
        self.add_rows(parent, rows.iter().copied(), (below, whole))
    }

    /// Adds the parts of `rows` as [`Self::add_level`] does, where all rows together have the size `below`. It asks for no more rows than are drawn.
    pub(crate) fn add_rows(&mut self, parent: Option<ChartPart>, rows: impl IntoIterator<Item = (u32, u64)>, (below, whole): (u64, u64)) -> Vec<ChartPart> {
        let (level, mut offset) = parent.map_or((1, 0), |part| (part.level.saturating_add(1), part.offset));
        let first_color = parent.and_then(|part| part.color).unwrap_or_default();
        let part = |row, begin: u64, bytes: u64, color| {
            let (start, end) = (millionths(begin, whole), millionths(begin.saturating_add(bytes), whole));
            ChartPart { row, level, offset: begin, start, end, color }
        };
        let (mut added, mut together, mut rest) = (Vec::new(), None, below);
        for (place, (row, bytes)) in rows.into_iter().enumerate() {
            let color = first_color.wrapping_add(place) % COLOR_COUNT;
            let own = part(Some(row), offset, bytes, Some(color));
            if own.end.saturating_sub(own.start) < SMALLEST {
                together = Some(part(None, offset, rest, None)).filter(|small| small.end > small.start);
                break;
            }
            self.colors.insert(row, color);
            added.push(own);
            offset = offset.saturating_add(bytes);
            rest = rest.saturating_sub(bytes);
        }
        self.parts.extend(added.iter().copied().chain(together));
        added
    }

    /// Returns the parts, those of the innermost level first.
    pub(crate) fn parts(&self) -> &[ChartPart] {
        &self.parts
    }

    /// Returns the place of the color of the row `row`, if it is drawn by itself.
    pub(crate) fn color_of(&self, row: u32) -> Option<usize> {
        self.colors.get(&row).copied()
    }

    /// Returns how many levels there are.
    pub(crate) fn level_count(&self) -> usize {
        self.parts.iter().map(|part| part.level).max().unwrap_or_default()
    }

    /// Returns what stands at `place` of the drawing with `shape`.
    pub(crate) fn spot_at(&self, shape: &ChartShape, place: (f32, f32)) -> Option<ChartSpot> {
        let (across, depth) = shape.unrolled(self.level_count(), place)?;
        let mut levels = (0..=self.level_count()).zip(0_u16..);
        let (level, _) = levels.find(|(_, number)| depth < f32::from(*number) + 1.0)?;
        if level == 0 {
            return Some(ChartSpot::Middle);
        }
        let is_there = |part: &ChartPart| part.level == level && across >= part.start_share() && across < part.end_share();
        self.parts.iter().position(is_there).map(ChartSpot::Part)
    }
}

impl ChartPart {
    /// Returns where it begins, as a share of the whole.
    pub(crate) fn start_share(&self) -> f32 {
        share(self.start)
    }

    /// Returns where it ends, as a share of the whole.
    pub(crate) fn end_share(&self) -> f32 {
        share(self.end)
    }

    /// Returns how much of the whole it is.
    pub(crate) fn size_share(&self) -> f32 {
        share(self.end.saturating_sub(self.start))
    }
}

impl ChartForm {
    /// Returns what the state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Rings => "rings",
            Self::Bars => "bars",
        }
    }
}

impl ChartShape {
    /// Returns how wide a ring or how high a bar is when there are `level_count` levels.
    fn step(&self, level_count: usize) -> f32 {
        let levels = f32::from(u16::try_from(level_count).unwrap_or(u16::MAX));
        match self.form {
            ChartForm::Rings => self.width.min(self.height) / 2.0 / (levels + MIDDLE_SIZE),
            ChartForm::Bars => (self.height / (levels + 1.0)).min(self.bar_height),
        }
    }

    /// Returns the center of the rings.
    fn center(&self) -> (f32, f32) {
        (self.width / 2.0, self.height / 2.0)
    }

    /// Returns the share of the whole and the depth at `place`, where the middle has the depths below 1 and each level the next. It is `None` beside the bars.
    fn unrolled(&self, level_count: usize, (x, y): (f32, f32)) -> Option<(f32, f32)> {
        let step = self.step(level_count);
        if step <= 0.0 {
            return None;
        }
        match self.form {
            ChartForm::Rings => {
                let (share, distance) = place_on_circle(self.center(), (x, y));
                let depth = distance / step - MIDDLE_SIZE + 1.0;
                Some((share, if depth < 1.0 { 0.0 } else { depth }))
            }
            ChartForm::Bars => ((0.0..self.width).contains(&x) && y >= 0.0).then(|| (x / self.width, y / step)),
        }
    }

    /// Returns the corners of `part`, or of what is in the middle, in a drawing with `level_count` levels.
    pub(crate) fn corners(&self, part: Option<&ChartPart>, level_count: usize) -> Vec<(f32, f32)> {
        let step = self.step(level_count);
        let level = f32::from(u16::try_from(part.map_or(0, |known| known.level)).unwrap_or(u16::MAX));
        let (start, end) = part.map_or((0.0, 1.0), |known| (known.start_share(), known.end_share()));
        match self.form {
            ChartForm::Rings => {
                let outer = (level + MIDDLE_SIZE) * step;
                ring_corners(self.center(), (if part.is_some() { outer - step } else { 0.0 }, outer), (start, end))
            }
            ChartForm::Bars => {
                let (left, right, top) = (start * self.width, end * self.width, level * step);
                vec![(left, top), (right, top), (right, top + step), (left, top + step)]
            }
        }
    }

    /// Returns where the text of the middle stands: its left and upper edge and its size.
    pub(crate) fn middle_box(&self, level_count: usize) -> (f32, f32, f32, f32) {
        let step = self.step(level_count);
        match self.form {
            ChartForm::Rings => {
                let radius = MIDDLE_SIZE * step;
                (self.width / 2.0 - radius, self.height / 2.0 - radius, radius * 2.0, radius * 2.0)
            }
            ChartForm::Bars => (0.0, 0.0, self.width, step),
        }
    }
}

/// Returns `part` in millionths of `whole`.
fn millionths(part: u64, whole: u64) -> u32 {
    let found = u128::from(part).saturating_mul(u128::from(WHOLE)).checked_div(u128::from(whole)).unwrap_or_default();
    u32::try_from(found).unwrap_or(WHOLE).min(WHOLE)
}

/// Returns `millionths` as a share.
fn share(millionths: u32) -> f32 {
    let part = |value: u32| f32::from(u16::try_from(value).unwrap_or(u16::MAX));
    part(millionths / 1_000).mul_add(1_000.0, part(millionths % 1_000)) / 1_000_000.0
}

#[cfg(test)]
#[path = "../tests/unit/dominator_chart.rs"]
mod tests;
