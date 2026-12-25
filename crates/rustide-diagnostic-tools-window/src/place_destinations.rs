//! The [`PlaceDestinations`] type: where the paths of the places of pauses led (DIAGTOOLS-148).

use std::collections::VecDeque;

use rustide_platform::PathDestination;

use crate::run_stretches::RunStretches;

/// Where the path of the place of each pause led when the program paused there, by the number of its event. It is kept, because a link can be turned later.
#[derive(Debug, Clone, Default)]
pub(crate) struct PlaceDestinations(VecDeque<(u64, PathDestination)>);

impl PlaceDestinations {
    /// Adds that the path of the event `number`, which is later than all others, led to `destination`. As many are kept as there are stretches, and the oldest
    /// are left out.
    pub(crate) fn push(&mut self, number: u64, destination: PathDestination) {
        if self.0.len() >= RunStretches::CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back((number, destination));
    }

    /// Returns where the path of the event `number` led; `None` when nobody has found that out.
    pub(crate) fn of(&self, number: u64) -> Option<&PathDestination> {
        let position = self.0.binary_search_by_key(&number, |(event, _)| *event).ok()?;
        self.0.get(position).map(|(_, destination)| destination)
    }
}

#[cfg(test)]
#[path = "../tests/unit/place_destinations.rs"]
mod tests;
