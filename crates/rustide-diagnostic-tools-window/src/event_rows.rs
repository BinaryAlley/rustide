//! The [`EventRows`] type: the rows of the tab Events (DIAGTOOLS-070, DIAGTOOLS-072).

use std::sync::Arc;

use rustide_user_interface::ListRows;

use crate::session_event::SessionEvent;

/// What tells a row apart from every other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EventRowKey {
    /// The row of the event with this number.
    Event(u64),
    /// The row below it with the link to its source code, while it is selected.
    Link(u64),
}

/// The rows that are listed at one moment: the events in the order of their numbers, and the row with the link below the selected one.
#[derive(Debug, Clone, Default)]
pub(crate) struct EventRows {
    /// The events.
    events: Arc<[Arc<SessionEvent>]>,
    /// Which of them has the row with the link below it, by its place among them.
    linked: Option<usize>,
    /// The number of the pause that the program stands at.
    present: Option<u64>,
}

impl EventRows {
    /// Returns the rows of `events`, which are in the order of their numbers, with a link below the event `selected` when that has a place.
    pub(crate) fn new(events: Vec<Arc<SessionEvent>>, selected: Option<u64>) -> Self {
        let place_of = |number: u64| events.binary_search_by_key(&number, |event| event.number()).ok();
        let linked = selected.and_then(place_of).filter(|place| events.get(*place).is_some_and(|event| event.place().is_some()));
        Self { events: events.into(), linked, present: None }
    }

    /// Returns the rows with the mark of the present at the pause `present`.
    pub(crate) const fn with_present(mut self, present: Option<u64>) -> Self {
        self.present = present;
        self
    }

    /// Returns whether the program stands at the event of the row at `position`.
    pub(crate) fn is_present(&self, position: usize) -> bool {
        self.event(position).is_some_and(|event| self.present == Some(event.number()))
    }

    /// Returns the event whose row, or whose link, is at `position`.
    pub(crate) fn event(&self, position: usize) -> Option<&SessionEvent> {
        self.events.get(self.place_at(position)).map(AsRef::as_ref)
    }

    /// Returns whether the row at `position` is the one with the link.
    pub(crate) fn is_link(&self, position: usize) -> bool {
        self.linked.is_some_and(|place| place.saturating_add(1) == position)
    }

    /// Returns the place among the events of the one that the row at `position` is about.
    fn place_at(&self, position: usize) -> usize {
        let is_below_the_link = self.linked.is_some_and(|place| position > place);
        position.saturating_sub(usize::from(is_below_the_link))
    }
}

impl ListRows for EventRows {
    type Key = EventRowKey;

    fn row_count(&self) -> usize {
        self.events.len().saturating_add(usize::from(self.linked.is_some()))
    }

    fn key_at(&self, position: usize) -> Option<EventRowKey> {
        let number = self.event(position)?.number();
        Some(if self.is_link(position) { EventRowKey::Link(number) } else { EventRowKey::Event(number) })
    }

    fn position(&self, key: EventRowKey) -> Option<usize> {
        let (EventRowKey::Event(number) | EventRowKey::Link(number)) = key;
        let place = self.events.binary_search_by_key(&number, |event| event.number()).ok()?;
        match key {
            EventRowKey::Event(_) => Some(place.saturating_add(usize::from(self.linked.is_some_and(|linked| place > linked)))),
            EventRowKey::Link(_) => (self.linked == Some(place)).then(|| place.saturating_add(1)),
        }
    }
}
