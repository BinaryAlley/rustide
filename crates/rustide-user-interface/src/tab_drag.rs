//! The [`TabDrag`] type: a tab dragged along its row to a new place, that of a document (DOCWELL-025) or of a tool window (DOCK-077).

use std::ops::RangeInclusive;

use gpui::{Bounds, Pixels, Point};

use crate::pointer_capture::DRAG_THRESHOLD;

/// A press on the tab of a `T`, such as a document or a tool window, which becomes a drag along the strip once the pointer has moved a few pixels. From then
/// on the strip shows the tab in the place of the tab that the pointer came onto last.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabDrag<T> {
    /// What the dragged tab is of.
    item: T,
    /// Where the press was.
    start: Point<Pixels>,
    /// The tab's index in tab order when the press began.
    original_index: usize,
    /// The places the tab may land on: it stays on its side of the boundary between pinned and unpinned tabs.
    allowed: RangeInclusive<usize>,
    /// Where the other tabs were when the press became a drag, before any of them changed places with the dragged one.
    first_places: Vec<OtherTab>,
    /// Where the tab stands now, once the press has become a drag.
    target: Option<usize>,
}

/// What a pointer move does to a tab drag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TabDragStep {
    /// The drag goes on.
    Continues,
    /// The pointer left the strip vertically: the drag along the strip ends without moving the tab.
    LeftTheStrip,
}

/// The tabs as the strip shows them during a drag. Hidden tabs are not among them.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ShownTabs {
    /// Where the dragged tab is drawn.
    pub(crate) dragged: Option<Bounds<Pixels>>,
    /// The other tabs, in tab order.
    pub(crate) others: Vec<OtherTab>,
}

/// A tab beside the dragged one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OtherTab {
    /// Its place among the other tabs in tab order, hidden ones included. The drag does not change it.
    pub(crate) index: usize,
    /// Where it is drawn.
    pub(crate) bounds: Bounds<Pixels>,
}

impl<T> TabDrag<T> {
    /// Starts watching a press at `start` on the tab of `item`, at `original_index` in tab order. `allowed` are the places the tab may land on.
    pub(crate) const fn new(item: T, start: Point<Pixels>, original_index: usize, allowed: RangeInclusive<usize>) -> Self {
        Self { item, start, original_index, allowed, first_places: Vec::new(), target: None }
    }

    /// Returns what the dragged tab is of.
    pub(crate) const fn item(&self) -> &T {
        &self.item
    }

    /// Returns where the press was.
    pub(crate) const fn start(&self) -> Point<Pixels> {
        self.start
    }

    /// Returns where the tab stands now in tab order, once the press has become a drag.
    pub(crate) const fn target(&self) -> Option<usize> {
        self.target
    }

    /// Returns where the tab lands when the button is released now, if that is a different place.
    pub(crate) fn landing(&self) -> Option<usize> {
        self.target.filter(|target| *target != self.original_index)
    }

    /// Puts the dragged one of `tabs`, which are in tab order, where it stands now. `is_of` says whether a tab is that of an item.
    pub(crate) fn arrange<Tab>(&self, tabs: &mut Vec<Tab>, is_of: impl Fn(&Tab, &T) -> bool) {
        if let Some(target) = self.target
            && let Some(current) = tabs.iter().position(|tab| is_of(tab, &self.item))
        {
            let dragged = tabs.remove(current);
            tabs.insert(target.min(tabs.len()), dragged);
        }
    }

    /// Puts the tab back where it was when the press began. It can be dragged from there again.
    pub(crate) fn put_back(&mut self) {
        self.target = None;
    }

    /// Follows the pointer to `position`, over the strip that shows the tabs as `shown` says, as [`Self::follow_along`] does; a pointer further than
    /// `strip_height` above or below the press ends the drag along the strip.
    pub(crate) fn follow(&mut self, position: Point<Pixels>, strip_height: f32, shown: &ShownTabs) -> TabDragStep {
        if f32::from((position.y - self.start.y).abs()) > strip_height {
            return TabDragStep::LeftTheStrip;
        }
        self.follow_along(position, shown);
        TabDragStep::Continues
    }

    /// Follows the pointer to `position` along the strip that shows the tabs as `shown` says, however far above or below it. The press becomes a drag once the
    /// pointer has moved far enough.
    pub(crate) fn follow_along(&mut self, position: Point<Pixels>, shown: &ShownTabs) {
        let moved = f32::from((position.x - self.start.x).abs().max((position.y - self.start.y).abs()));
        if self.target.is_none() && moved < DRAG_THRESHOLD {
            return;
        }
        if self.target.is_none() {
            self.first_places.clone_from(&shown.others);
        }
        let place = self.place_at(position, self.target.unwrap_or(self.original_index), shown);
        self.target = Some(place.clamp(*self.allowed.start(), *self.allowed.end()));
    }

    /// Returns where the tab, which stands at `current`, stands once the pointer is at `position`: in the place of the tab there, or after the last tab of the
    /// row when the pointer is in the free space behind it.
    fn place_at(&self, position: Point<Pixels>, current: usize, shown: &ShownTabs) -> usize {
        let tops = || shown.others.iter().map(|other| other.bounds.top()).chain(shown.dragged.map(|dragged| dragged.top()));
        let above_the_pointer = tops().filter(|top| *top <= position.y).reduce(Pixels::max);
        let Some(row_top) = above_the_pointer.or_else(|| tops().reduce(Pixels::min)) else { return current };
        let is_reached = |bounds: &Bounds<Pixels>| bounds.top() == row_top && bounds.left() <= position.x && position.x < bounds.right();
        if shown.dragged.as_ref().is_some_and(is_reached) {
            return current;
        }
        let mut in_row = shown.others.iter().filter(|other| other.bounds.top() == row_top);
        if let Some(other) = in_row.clone().find(|other| is_reached(&other.bounds)) {
            let is_before = other.index < current;
            let have_changed_places = is_before != (other.index < self.original_index);
            // A wide tab is still under the pointer after the change. Without this they would change back at the next movement.
            let is_on_its_first_place = self.first_places.iter().any(|first| first.index == other.index && is_reached(&first.bounds));
            return match (have_changed_places && is_on_its_first_place, is_before) {
                (true, _) => current,
                (false, true) => other.index,
                (false, false) => other.index + 1,
            };
        }
        in_row.next_back().filter(|last| last.bounds.right() <= position.x).map_or(current, |last| last.index + 1)
    }
}

#[cfg(test)]
#[path = "../tests/unit/tab_drag.rs"]
mod tests;
