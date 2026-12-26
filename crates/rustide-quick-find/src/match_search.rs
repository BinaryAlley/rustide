//! The [`MatchSearch`] type.

use std::{
    borrow::Cow,
    ops::Range,
    sync::{Arc, atomic::AtomicBool},
};

use rustide_text::ByteOffset;
use rustide_text_search::SnapshotSearch;

use crate::{joined_layout::JoinedLayout, search_step::StepDirection};

/// Finds the match that a step goes to (QUICKFIND-011). It looks at the matches in parts, from the start of the text, because only the first 1,000,000 of them
/// are kept.
#[derive(Debug, Clone)]
pub(crate) struct MatchSearch {
    /// Which way the step goes.
    direction: StepDirection,
    /// Where it begins: the next match begins there or after it, the previous one before it.
    origin: ByteOffset,
    /// Whether a previous match has to end there or before it too.
    ends_before_origin: bool,
    /// What is selected, which is not gone to again unless there is no other match.
    selected: Option<Range<ByteOffset>>,
    /// Where the lines of both texts of a comparison are, when a match with something of a removed line does not count.
    only_replaceable: Option<Arc<JoinedLayout>>,
    /// The first match of the text.
    first: Option<Range<ByteOffset>>,
    /// The last match seen before the origin.
    before: Option<Range<ByteOffset>>,
    /// The last match seen.
    last: Option<Range<ByteOffset>>,
}

/// The search was stopped before it came to an end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SearchStopped;

/// The match that a step goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MatchInStep {
    /// Where it is.
    pub(crate) place: Range<ByteOffset>,
    /// Whether the search began again at the other end of the text to get there.
    pub(crate) has_begun_again: bool,
}

impl MatchSearch {
    /// Creates the search for the match that lies in `direction` from `origin` and is not `selected`.
    pub(crate) const fn new(direction: StepDirection, origin: ByteOffset, selected: Option<Range<ByteOffset>>) -> Self {
        Self { direction, origin, ends_before_origin: false, selected, only_replaceable: None, first: None, before: None, last: None }
    }

    /// Makes a previous match one that lies before the origin with all of it, and not only with its start.
    #[must_use]
    pub(crate) const fn ending_before_origin(mut self) -> Self {
        self.ends_before_origin = true;
        self
    }

    /// Makes it pass over matches with something of a removed line, which `layout` tells. Those given to [`Self::look_at`] have to be without them already.
    #[must_use]
    pub(crate) fn passing_over_removed_lines(mut self, layout: Option<&Arc<JoinedLayout>>) -> Self {
        self.only_replaceable = layout.cloned();
        self
    }

    /// Returns where a search in this direction begins.
    pub(crate) const fn origin(&self) -> ByteOffset {
        self.origin
    }

    /// Looks at `places`, the matches that follow those it has seen. It returns the match once it is certain, and then needs no more.
    pub(crate) fn look_at(&mut self, places: &[Range<ByteOffset>]) -> Option<MatchInStep> {
        if self.first.is_none() {
            self.first = places.first().cloned();
        }
        if let Some(last) = places.last() {
            self.last = Some(last.clone());
        }
        let ends_before = self.ends_before_origin && self.direction == StepDirection::Previous;
        let index = places.partition_point(|place| if ends_before { place.end <= self.origin } else { place.start < self.origin });
        let is_new = |place: &&Range<ByteOffset>| self.selected.as_ref() != Some(*place);
        let (before, after) = places.split_at_checked(index)?;
        let place = match self.direction {
            StepDirection::Next => after.iter().find(is_new).cloned(),
            StepDirection::Previous => {
                if let Some(place) = before.iter().rev().find(is_new) {
                    self.before = Some(place.clone());
                }
                // Only a match after the origin shows that no more come before it.
                self.before.clone().filter(|_| !after.is_empty())
            }
        };
        place.map(|found| MatchInStep { place: found, has_begun_again: false })
    }

    /// Returns the match after all were seen, or `None` when there is none in the whole text.
    pub(crate) fn finish(self) -> Option<MatchInStep> {
        let (found, other_end) = match self.direction {
            StepDirection::Next => (None, self.first),
            StepDirection::Previous => (self.before, self.last),
        };
        let has_begun_again = found.is_none();
        found.or(other_end).map(|place| MatchInStep { place, has_begun_again })
    }

    /// Looks at `counted` and then at all matches that `rest` finds after them. Call it off the user interface thread. It returns the match, if there is one.
    ///
    /// # Errors
    ///
    /// Returns [`SearchStopped`] when `is_stopped` was set meanwhile.
    pub(crate) fn run(
        mut self,
        counted: &[Range<ByteOffset>],
        rest: &Arc<SnapshotSearch>,
        is_stopped: &AtomicBool,
    ) -> Result<Option<MatchInStep>, SearchStopped> {
        let mut found = self.look_at(&self.counting(counted));
        let mut last = counted.last().cloned();
        while found.is_none() {
            let Some(previous) = last else { break };
            let more = rest.matches_after(&previous, is_stopped).ok_or(SearchStopped)?;
            found = self.look_at(&self.counting(&more.ranges));
            last = more.ranges.last().filter(|_| more.has_more).cloned();
        }
        Ok(found.or_else(|| self.finish()))
    }

    /// Returns those of `places` that count.
    fn counting<'places>(&self, places: &'places [Range<ByteOffset>]) -> Cow<'places, [Range<ByteOffset>]> {
        match &self.only_replaceable {
            Some(layout) => places.iter().filter(|place| layout.can_replace(place)).cloned().collect(),
            None => places.into(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/match_search.rs"]
mod tests;
