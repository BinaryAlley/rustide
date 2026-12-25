//! The [`CollectionMarks`] type: the garbage collections of the session (DIAGTOOLS-043, DIAGTOOLS-111, DIAGTOOLS-132).

use crate::{numbers::from_count, session_time::SessionTime, time_view::TimeView};

/// How many pixels two marks are apart at least. What is nearer cannot be told apart.
const LEAST_DISTANCE: f64 = 2.0;

/// A garbage collection, or neighboring ones that were joined to save memory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CollectionMark {
    /// When it was.
    pub(crate) time: SessionTime,
    /// Its generation.
    pub(crate) generation: u8,
}

/// The collections in the order of their times.
#[derive(Debug, Clone, Default)]
pub(crate) struct CollectionMarks {
    /// Those that are kept.
    marks: Vec<CollectionMark>,
    /// How many there were.
    count: u64,
}

impl CollectionMarks {
    /// How many are kept at most.
    pub(crate) const CAPACITY: usize = 20_000;

    /// Adds a collection of `generation` at `time`.
    pub(crate) fn push(&mut self, time: SessionTime, generation: u8) {
        if self.marks.len() >= Self::CAPACITY {
            self.join_old_marks();
        }
        let time = self.marks.last().map_or(time, |last| last.time.later_of(time));
        self.marks.push(CollectionMark { time, generation });
        self.count = self.count.saturating_add(1);
    }

    /// Returns those to draw in `view`: one for each two columns of pixels at most.
    pub(crate) fn drawn(&self, view: &TimeView) -> Vec<CollectionMark> {
        let mut drawn = Vec::new();
        let mut place = self.marks.partition_point(|mark| mark.time < view.start());
        while let Some(mark) = self.marks.get(place).filter(|mark| mark.time <= view.end()) {
            drawn.push(*mark);
            let next = LEAST_DISTANCE.mul_add(view.milliseconds_per_pixel(), mark.time.milliseconds());
            let after = self.marks.partition_point(|other| other.time.milliseconds() < next);
            place = after.max(place.saturating_add(1));
        }
        drawn
    }

    /// Returns the one nearest to `time`, when it is at most `tolerance` milliseconds away.
    pub(crate) fn nearest(&self, time: SessionTime, tolerance: f64) -> Option<CollectionMark> {
        let place = self.marks.partition_point(|mark| mark.time < time);
        let beside = [place.checked_sub(1), Some(place)].into_iter().flatten().filter_map(|index| self.marks.get(index));
        let distance = |mark: &CollectionMark| (mark.time.milliseconds() - time.milliseconds()).abs();
        beside.min_by(|one, other| distance(one).total_cmp(&distance(other))).filter(|mark| distance(mark) <= tolerance).copied()
    }

    /// Returns how many there were in the whole session.
    pub(crate) const fn count(&self) -> u64 {
        self.count
    }

    /// Returns how many are kept.
    #[cfg(test)]
    pub(crate) const fn kept(&self) -> usize {
        self.marks.len()
    }

    /// Joins those of the oldest three quarters that are nearest to each other, so that half of these stay at most, evenly over their time.
    fn join_old_marks(&mut self) {
        let recent = self.marks.split_off(self.marks.len() / 4 * 3);
        let ends = self.marks.first().zip(self.marks.last());
        let span = ends.map_or(0.0, |(first, last)| last.time.milliseconds() - first.time.milliseconds());
        let distance = span / from_count(self.marks.len() / 2);
        self.marks.dedup_by(|later, kept| {
            let is_near = later.time.milliseconds() - kept.time.milliseconds() <= distance;
            if is_near {
                kept.generation = kept.generation.max(later.generation);
            }
            is_near
        });
        self.marks.extend(recent);
    }
}

#[cfg(test)]
#[path = "../tests/unit/collection_marks.rs"]
mod tests;
