//! The [`RunStretches`] type: the stretches that the program ran between two pauses, the bars of the track Events (DIAGTOOLS-050 to DIAGTOOLS-052).

use std::collections::VecDeque;

use crate::{
    pause::{EventPlace, PauseKind},
    session_time::SessionTime,
    time_span::TimeSpan,
    time_view::TimeView,
};

/// A stretch that the program ran.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunStretch {
    /// From when to when.
    pub(crate) span: TimeSpan,
    /// The number of the event that ended it.
    pub(crate) event: u64,
    /// Why the program paused at its end.
    pub(crate) kind: PauseKind,
    /// Where the program paused, when that is known.
    pub(crate) place: Option<EventPlace>,
}

/// The stretches in the order of their times.
#[derive(Debug, Clone, Default)]
pub(crate) struct RunStretches(VecDeque<RunStretch>);

impl RunStretches {
    /// How many are kept at most; the oldest are left out (DIAGTOOLS-135).
    pub(crate) const CAPACITY: usize = 10_000;

    /// Adds `stretch`, which is later than all others.
    pub(crate) fn push(&mut self, stretch: RunStretch) {
        if self.0.len() >= Self::CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(stretch);
    }

    /// Adds that the program paused at `place` at the end of the one that the event `number` ended.
    pub(crate) fn set_place(&mut self, number: u64, place: &EventPlace) {
        let stretch = self.0.binary_search_by_key(&number, |stretch| stretch.event).ok().and_then(|position| self.0.get_mut(position));
        if let Some(ended) = stretch {
            ended.place = Some(place.clone());
        }
    }

    /// Returns the number of the event that ended the last one.
    pub(crate) fn last_event(&self) -> Option<u64> {
        self.0.back().map(|stretch| stretch.event)
    }

    /// Returns those to draw in `view`. One that ends in the same column of pixels as the one before it is left out.
    pub(crate) fn drawn(&self, view: &TimeView) -> Vec<&RunStretch> {
        let mut drawn = Vec::new();
        let mut place = self.0.partition_point(|stretch| stretch.span.end() < view.start());
        while let Some(stretch) = self.0.get(place).filter(|stretch| stretch.span.start() <= view.end()) {
            drawn.push(stretch);
            let next = stretch.span.end().milliseconds() + view.milliseconds_per_pixel();
            let after = self.0.partition_point(|other| other.span.end().milliseconds() < next);
            place = after.max(place.saturating_add(1));
        }
        drawn
    }

    /// Returns the one that `time` lies in.
    pub(crate) fn at(&self, time: SessionTime) -> Option<&RunStretch> {
        let place = self.0.partition_point(|stretch| stretch.span.end() < time);
        self.0.get(place).filter(|stretch| stretch.span.holds(time))
    }

    /// Returns the one that the event `number` ended.
    pub(crate) fn of_event(&self, number: u64) -> Option<&RunStretch> {
        let place = self.0.binary_search_by_key(&number, |stretch| stretch.event).ok()?;
        self.0.get(place)
    }

    /// Returns how many are kept.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
#[path = "../tests/unit/run_stretches.rs"]
mod tests;
