//! The [`EventLog`] type: the events of the session with the filter and the search of the tab Events (DIAGTOOLS-070 to DIAGTOOLS-076).

use std::{collections::VecDeque, ops::Range, sync::Arc};

use rustide_user_interface::TimeSpan;
use rustide_workspace::characters_in_one_line;

use crate::{
    event_rows::EventRows,
    pause::EventPlace,
    session_event::{EventKind, FilterKind, NewEvent, SessionEvent},
};

/// How many characters of the text of an event are kept (DIAGTOOLS-135).
const TEXT_LIMIT: usize = 1_000;

/// A kind of events that can be filtered out.
#[derive(Debug, Clone, Copy)]
struct KindFilter {
    /// The kind.
    kind: FilterKind,
    /// How many events of it are kept.
    count: usize,
    /// Whether they are listed.
    is_shown: bool,
}

/// The events of the session.
#[derive(Debug, Clone)]
pub(crate) struct EventLog {
    /// Those that are kept, the oldest first.
    events: VecDeque<Arc<SessionEvent>>,
    /// Those of them that the filter and the search let through.
    matching: VecDeque<Arc<SessionEvent>>,
    /// The kinds, in the order of the menu.
    filters: [KindFilter; 2],
    /// What is searched for, in lowercase.
    searched: String,
    /// The number of the next event.
    next_number: u64,
}

impl EventLog {
    /// How many events are kept at most; the oldest are left out (DIAGTOOLS-076).
    pub(crate) const CAPACITY: usize = 10_000;

    /// Adds `event`, no earlier than the one before it, and returns its number.
    pub(crate) fn push(&mut self, mut event: NewEvent) -> u64 {
        if let Some(last) = self.events.back() {
            event.time = event.time.later_of(last.time());
        }
        event.text = kept_text(&event.text);
        if self.events.len() >= Self::CAPACITY {
            self.leave_out_the_oldest();
        }
        let added = Arc::new(SessionEvent::new(self.next_number, event));
        self.next_number = self.next_number.saturating_add(1);
        if let Some(filter) = self.filter_of(added.kind()) {
            filter.count = filter.count.saturating_add(1);
        }
        if self.lets_through(&added) {
            self.matching.push_back(Arc::clone(&added));
        }
        self.events.push_back(added);
        self.next_number.saturating_sub(1)
    }

    /// Adds that the kept event `number` happened at `place`. The search can find it by that now, or miss it.
    pub(crate) fn set_place(&mut self, number: u64, place: &EventPlace) {
        let Ok(position) = self.events.binary_search_by_key(&number, |event| event.number()) else { return };
        let Some(kept) = self.events.get_mut(position) else { return };
        let placed = Arc::new(kept.placed(place));
        *kept = Arc::clone(&placed);
        let is_listed = self.lets_through(&placed);
        match (self.matching.binary_search_by_key(&number, |event| event.number()), is_listed) {
            (Ok(listed), true) => {
                if let Some(shown) = self.matching.get_mut(listed) {
                    *shown = placed;
                }
            }
            (Ok(listed), false) => drop(self.matching.remove(listed)),
            (Err(missing), true) => self.matching.insert(missing, placed),
            (Err(_), false) => {}
        }
    }

    /// Returns the rows to list: the events of `stretch`, or of the whole session, that the filter and the search let through, with a link below the event
    /// `selected`.
    pub(crate) fn rows(&self, stretch: Option<TimeSpan>, selected: Option<u64>) -> EventRows {
        EventRows::new(self.matching.range(places(&self.matching, stretch)).cloned().collect(), selected)
    }

    /// Returns the rows of [`Self::rows`] without a link, and of them only those of the events that `is_wanted` holds for.
    pub(crate) fn rows_where(&self, stretch: Option<TimeSpan>, is_wanted: impl Fn(&SessionEvent) -> bool) -> EventRows {
        EventRows::new(self.matching.range(places(&self.matching, stretch)).filter(|event| is_wanted(event)).cloned().collect(), None)
    }

    /// Returns whether `event` has the text that is searched for.
    pub(crate) fn finds(&self, event: &SessionEvent) -> bool {
        event.has_text(&self.searched)
    }

    /// Returns the kept event `number`.
    pub(crate) fn event(&self, number: u64) -> Option<&SessionEvent> {
        let place = self.events.binary_search_by_key(&number, |event| event.number()).ok()?;
        self.events.get(place).map(AsRef::as_ref)
    }

    /// Returns the kinds that have events, how many, and whether they are listed (DIAGTOOLS-074).
    pub(crate) fn kinds(&self) -> impl Iterator<Item = (FilterKind, usize, bool)> {
        self.filters.iter().filter(|filter| filter.count > 0).map(|filter| (filter.kind, filter.count, filter.is_shown))
    }

    /// Lists the events of `kind` when they were not, and the other way around.
    pub(crate) fn toggle_kind(&mut self, kind: FilterKind) {
        for filter in &mut self.filters {
            filter.is_shown ^= filter.kind == kind;
        }
        self.filter_again();
    }

    /// Lists only the events with `text` in one of their columns, whatever the capitals (DIAGTOOLS-075).
    pub(crate) fn search(&mut self, text: &str) {
        self.searched = text.to_lowercase();
        self.filter_again();
    }

    /// Returns how many of the kept events lie in `stretch`, or in the whole session, whatever the filter and the search let through.
    pub(crate) fn count_in(&self, stretch: Option<TimeSpan>) -> usize {
        places(&self.events, stretch).len()
    }

    /// Returns how many of the oldest events were left out.
    pub(crate) fn left_out(&self) -> usize {
        self.events.front().map_or(0, |oldest| usize::try_from(oldest.number()).unwrap_or(usize::MAX))
    }

    /// Takes the oldest event away.
    fn leave_out_the_oldest(&mut self) {
        let Some(oldest) = self.events.pop_front() else { return };
        if let Some(filter) = self.filter_of(oldest.kind()) {
            filter.count = filter.count.saturating_sub(1);
        }
        if self.matching.front().is_some_and(|event| event.number() == oldest.number()) {
            self.matching.pop_front();
        }
    }

    /// Looks through all events again, after the user changed the filter or the search.
    fn filter_again(&mut self) {
        self.matching = self.events.iter().filter(|event| self.lets_through(event)).cloned().collect();
    }

    /// Returns whether the filter and the search let `event` through.
    fn lets_through(&self, event: &SessionEvent) -> bool {
        let kind = event.kind().filter_kind();
        let is_shown = self.filters.iter().all(|filter| filter.is_shown || Some(filter.kind) != kind);
        is_shown && self.finds(event)
    }

    /// Returns the filter that events of `kind` have.
    fn filter_of(&mut self, kind: EventKind) -> Option<&mut KindFilter> {
        self.filters.iter_mut().find(|filter| Some(filter.kind) == kind.filter_kind())
    }
}

impl Default for EventLog {
    fn default() -> Self {
        let filters = FilterKind::ALL.map(|kind| KindFilter { kind, count: 0, is_shown: true });
        Self { events: VecDeque::new(), matching: VecDeque::new(), filters, searched: String::new(), next_number: 0 }
    }
}

/// Returns where those of `events` are that lie in `stretch`, or all without one.
fn places(events: &VecDeque<Arc<SessionEvent>>, stretch: Option<TimeSpan>) -> Range<usize> {
    stretch.map_or(0..events.len(), |span| {
        let first = events.partition_point(|event| span.is_before(event.time()));
        first..events.partition_point(|event| event.time() <= span.end()).max(first)
    })
}

/// Returns the beginning of `text` as one line, with a sign behind it when that is not all of it (DIAGTOOLS-135).
fn kept_text(text: &str) -> String {
    let mut letters = characters_in_one_line(text.trim());
    let mut kept: String = letters.by_ref().take(TEXT_LIMIT).collect();
    if letters.next().is_some() {
        kept.push('\u{2026}');
    }
    kept
}

#[cfg(test)]
#[path = "../tests/unit/event_log.rs"]
mod tests;
