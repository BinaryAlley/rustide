//! The [`ValueSeries`] type: the values of a graph, kept so that drawing them costs as much as the graph is wide and not as much as the session was long
//! (DIAGTOOLS-110, DIAGTOOLS-111).

use std::{iter, ops::Range};

use crate::{numbers::from_count, session_time::SessionTime, time_span::TimeSpan, time_view::TimeView};

/// How many extremes of one level a single one of the next level covers.
const FAN_OUT: usize = 16;

/// The milliseconds without a value from which on there is a gap in the graph (DIAGTOOLS-130).
const LONGEST_JOINED: f64 = 3_000.0;

/// How many pixels two values are apart from which on each is drawn as a dot (DIAGTOOLS-046).
const DOT_ROOM: f64 = 8.0;

/// The lowest and the highest one of some values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Extremes {
    /// The lowest value.
    pub(crate) lowest: f64,
    /// The highest value.
    pub(crate) highest: f64,
}

/// A value, or neighboring values that were joined to save memory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SeriesItem {
    /// When the first of its values came.
    pub(crate) time: SessionTime,
    /// When the last of its values came.
    end: SessionTime,
    /// Its lowest value.
    pub(crate) lowest: f64,
    /// Its highest value.
    pub(crate) highest: f64,
}

/// A corner of the line of a graph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GraphPoint {
    /// How many pixels right of the left edge of the view it is.
    pub(crate) x: f64,
    /// The value there.
    pub(crate) value: f64,
}

/// The values of a graph in the order of their times.
#[derive(Debug, Clone)]
pub(crate) struct ValueSeries {
    /// How many items are kept at most.
    capacity: usize,
    /// The values.
    items: Vec<SeriesItem>,
    /// The extremes of each [`FAN_OUT`] items, then of each [`FAN_OUT`] of those, and so on.
    levels: Vec<Vec<Extremes>>,
    /// The newest value.
    latest: Option<f64>,
    /// The largest value that ever came.
    largest: Option<f64>,
}

impl Extremes {
    /// Returns the extremes of the values of both.
    const fn and(self, other: Self) -> Self {
        Self { lowest: self.lowest.min(other.lowest), highest: self.highest.max(other.highest) }
    }
}

impl SeriesItem {
    /// Returns its extremes.
    const fn extremes(self) -> Extremes {
        Extremes { lowest: self.lowest, highest: self.highest }
    }

    /// Returns whether so much time lies between it and the item `next` that no line joins them.
    fn is_apart_from(self, next: Self, longest: f64) -> bool {
        next.time.milliseconds() - self.end.milliseconds() > longest
    }

    /// Returns it joined with the item `next`.
    const fn joined_with(self, next: Self) -> Self {
        let Extremes { lowest, highest } = self.extremes().and(next.extremes());
        Self { time: self.time, end: next.end, lowest, highest }
    }

    /// Returns the corners that it makes in `view`: one, or two when it has different values.
    fn points(self, view: &TimeView) -> impl Iterator<Item = GraphPoint> + use<> {
        let first = GraphPoint { x: view.x_of(self.time), value: self.lowest };
        let second = GraphPoint { x: view.x_of(self.end), value: self.highest };
        iter::once(first).chain((self.lowest < self.highest).then_some(second))
    }
}

impl ValueSeries {
    /// How many values are kept at most: four hours of measuring four times a second, and more than that with neighbors joined.
    pub(crate) const CAPACITY: usize = 65_536;

    /// Returns an empty series that keeps `capacity` items at most.
    pub(crate) const fn with_capacity(capacity: usize) -> Self {
        Self { capacity, items: Vec::new(), levels: Vec::new(), latest: None, largest: None }
    }

    /// Adds `value`, which was measured at `time`. One that is no number or negative is left out.
    pub(crate) fn push(&mut self, time: SessionTime, value: f64) {
        if !value.is_finite() || value < 0.0 {
            return;
        }
        if self.items.len() >= self.capacity {
            self.join_old_items();
        }
        let time = self.items.last().map_or(time, |last| last.end.later_of(time));
        self.append(SeriesItem { time, end: time, lowest: value, highest: value });
        self.latest = Some(value);
        self.largest = Some(self.largest.map_or(value, |largest| largest.max(value)));
    }

    /// Returns how many items there are.
    pub(crate) const fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns the newest value.
    pub(crate) const fn latest(&self) -> Option<f64> {
        self.latest
    }

    /// Returns the largest value that ever came.
    pub(crate) const fn largest(&self) -> Option<f64> {
        self.largest
    }

    /// Returns the item at `index`.
    pub(crate) fn item(&self, index: usize) -> Option<&SeriesItem> {
        self.items.get(index)
    }

    /// Returns where the items of `stretch` are, or all of them without one.
    pub(crate) fn range(&self, stretch: Option<TimeSpan>) -> Range<usize> {
        stretch.map_or(0..self.items.len(), |span| {
            let first = self.items.partition_point(|item| span.is_before(item.time));
            first..self.items.partition_point(|item| item.time <= span.end()).max(first)
        })
    }

    /// Returns the lowest and the highest value of the items in `range`, looking at few of them however many there are.
    pub(crate) fn extremes(&self, range: Range<usize>) -> Option<Extremes> {
        let end = range.end.min(self.items.len());
        let mut found: Option<Extremes> = None;
        let mut place = range.start;
        while place < end {
            let (extremes, next) = self.widest_block(place, end)?;
            found = Some(found.map_or(extremes, |so_far| so_far.and(extremes)));
            place = next;
        }
        found
    }

    /// Returns the value at `time`, on the line between the values beside it, and nothing where the graph has none.
    pub(crate) fn value_at(&self, time: SessionTime) -> Option<f64> {
        let next_place = self.items.partition_point(|item| item.time <= time);
        let before = *self.items.get(next_place.checked_sub(1)?)?;
        if time <= before.end {
            return Some(before.highest);
        }
        let next = *self.items.get(next_place)?;
        if before.is_apart_from(next, LONGEST_JOINED) {
            return None;
        }
        let share = (time.milliseconds() - before.end.milliseconds()) / (next.time.milliseconds() - before.end.milliseconds());
        Some((next.highest - before.highest).mul_add(share, before.highest))
    }

    /// Returns the corners of the lines to draw in `view`: at most two for each column of pixels, and one more item at each side, so that the line goes on
    /// to the edges. Where no value came for long, one line ends and another begins.
    pub(crate) fn runs(&self, view: &TimeView) -> Vec<Vec<GraphPoint>> {
        let inside = self.visible(view);
        let mut runs = Runs::default();
        if let Some(before) = inside.start.checked_sub(1).and_then(|place| self.items.get(place)) {
            runs.push(*before, before.points(view));
        }
        if from_count(inside.len()) <= view.width() {
            for item in self.items.get(inside.clone()).unwrap_or_default() {
                runs.push(*item, item.points(view));
            }
        } else {
            self.push_columns(&mut runs, inside.clone(), view);
        }
        if let Some(after) = self.items.get(inside.end) {
            runs.push(*after, after.points(view));
        }
        runs.finished
    }

    /// Returns whether the values in `view` are so far apart that each is drawn as a dot (DIAGTOOLS-046).
    pub(crate) fn has_dots(&self, view: &TimeView) -> bool {
        let shown = self.items.get(self.visible(view)).unwrap_or_default();
        let (Some(first), Some(last)) = (shown.first(), shown.last()) else { return true };
        (view.x_of(last.end) - view.x_of(first.time)) >= DOT_ROOM * from_count(shown.len().saturating_sub(1))
    }

    /// Returns where the items are that lie in `view`.
    fn visible(&self, view: &TimeView) -> Range<usize> {
        let first = self.items.partition_point(|item| item.end < view.start());
        first..self.items.partition_point(|item| item.time <= view.end()).max(first)
    }

    /// Adds the lowest and the highest value of each column of pixels of `view` to `runs`, for the items in `inside`.
    fn push_columns(&self, runs: &mut Runs, inside: Range<usize>, view: &TimeView) {
        let mut place = inside.start;
        let mut column = 0.0;
        while column < view.width() && place < inside.end {
            let edge = view.time_at(column + 1.0);
            let rest = self.items.get(place..inside.end).unwrap_or_default();
            let next = place.saturating_add(rest.partition_point(|item| item.time < edge));
            let ends = (self.items.get(place), next.checked_sub(1).and_then(|last| self.items.get(last)));
            if let ((Some(first), Some(last)), Some(extremes)) = (ends, self.extremes(place..next)) {
                let covered = SeriesItem { time: first.time, end: last.end, lowest: extremes.lowest, highest: extremes.highest };
                runs.push(covered, [extremes.lowest, extremes.highest].map(|value| GraphPoint { x: column + 0.5, value }));
            }
            place = next.max(place);
            column += 1.0;
        }
    }

    /// Returns the extremes of the widest block that begins at `place` and does not go beyond `end`, and where the next one begins.
    fn widest_block(&self, place: usize, end: usize) -> Option<(Extremes, usize)> {
        let mut found = (self.items.get(place)?.extremes(), place.saturating_add(1));
        let (mut size, mut index) = (1_usize, place);
        for level in &self.levels {
            if !index.is_multiple_of(FAN_OUT) {
                break;
            }
            size = size.saturating_mul(FAN_OUT);
            index /= FAN_OUT;
            let next = place.saturating_add(size);
            match level.get(index) {
                Some(extremes) if next <= end => found = (*extremes, next),
                Some(_) | None => break,
            }
        }
        Some(found)
    }

    /// Adds `item` at the end, and its values to the extremes of every level.
    fn append(&mut self, item: SeriesItem) {
        let mut index = self.items.len();
        self.items.push(item);
        for level in &mut self.levels {
            index /= FAN_OUT;
            match level.get_mut(index) {
                Some(extremes) => *extremes = extremes.and(item.extremes()),
                None => level.push(item.extremes()),
            }
        }
        // A level more is due when the uppermost one has got more than what one of the next covers.
        let uppermost = self.levels.last().map_or(self.items.len(), Vec::len);
        if uppermost > FAN_OUT {
            self.add_level();
        }
    }

    /// Adds a level over the uppermost one.
    fn add_level(&mut self) {
        let below: Vec<Extremes> = self.levels.last().cloned().unwrap_or_else(|| self.items.iter().map(|item| item.extremes()).collect());
        self.levels.push(below.chunks(FAN_OUT).filter_map(|block| block.iter().copied().reduce(Extremes::and)).collect());
    }

    /// Joins those of the oldest three quarters of the items that are nearest to each other, not over a gap unless there are only gaps.
    fn join_old_items(&mut self) {
        let old = self.items.len() / 4 * 3;
        let mut items = self.joined(old, LONGEST_JOINED);
        if items.len() >= self.capacity {
            items = self.joined(old, f64::INFINITY);
        }
        self.items.clear();
        self.levels.clear();
        for item in items {
            self.append(item);
        }
    }

    /// Returns the items with neighbors among the first `old` ones joined where they are no more than `longest` milliseconds apart. About half of the old ones
    /// stay, each for the same time, so that the beginning of a long session does not get coarser than the rest of it.
    fn joined(&self, old: usize, longest: f64) -> Vec<SeriesItem> {
        let mut items: Vec<SeriesItem> = Vec::with_capacity(self.items.len());
        let ends = self.items.first().zip(old.checked_sub(1).and_then(|last| self.items.get(last)));
        let span = ends.map_or(0.0, |(first, last)| last.end.milliseconds() - first.time.milliseconds());
        let distance = span / from_count((old / 2).max(1));
        for item in self.items.iter().take(old).copied() {
            match items.last_mut() {
                Some(before) if !before.is_apart_from(item, longest) && item.end.milliseconds() - before.time.milliseconds() <= distance => {
                    *before = before.joined_with(item);
                }
                Some(_) | None => items.push(item),
            }
        }
        items.extend(self.items.iter().skip(old));
        items
    }
}

impl Default for ValueSeries {
    fn default() -> Self {
        Self::with_capacity(Self::CAPACITY)
    }
}

/// The lines of a graph while they are put together.
#[derive(Debug, Default)]
struct Runs {
    /// The lines.
    finished: Vec<Vec<GraphPoint>>,
    /// What was added last.
    last: Option<SeriesItem>,
}

impl Runs {
    /// Adds the corners `points` of `item` to the last line, or to a new one after a gap.
    fn push(&mut self, item: SeriesItem, points: impl IntoIterator<Item = GraphPoint>) {
        let goes_on = self.last.is_some_and(|last| !last.is_apart_from(item, LONGEST_JOINED));
        match self.finished.last_mut() {
            Some(run) if goes_on => run.extend(points),
            Some(_) | None => self.finished.push(points.into_iter().collect()),
        }
        self.last = Some(item);
    }
}

#[cfg(test)]
#[path = "../tests/unit/value_series.rs"]
mod tests;
