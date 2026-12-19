//! The [`TabDrag`] type: a document tab dragged along the tab strip to a new place (DOCWELL-025).

use std::{ops::RangeInclusive, path::PathBuf};

use gpui::{Bounds, Pixels, Point};

use crate::pointer_capture::DRAG_THRESHOLD;

/// A press on a document tab, which becomes a drag along the strip once the pointer has moved a few pixels.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabDrag {
    /// The dragged tab's document.
    path: PathBuf,
    /// Where the press was.
    start: Point<Pixels>,
    /// The tab's index in tab order when the press began.
    original_index: usize,
    /// Where the other tabs were drawn when the press began, in tab order.
    others: Vec<Bounds<Pixels>>,
    /// The places the tab may land on: it stays on its side of the boundary between pinned and unpinned tabs.
    allowed: RangeInclusive<usize>,
    /// Where the tab would land, once the press has become a drag.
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

impl TabDrag {
    /// Starts watching a press at `start` on the tab of `path`, at `original_index` in tab order. `others` are where
    /// the other tabs were drawn, in tab order, and `allowed` the places the tab may land on.
    pub(crate) const fn new(path: PathBuf, start: Point<Pixels>, original_index: usize, others: Vec<Bounds<Pixels>>, allowed: RangeInclusive<usize>) -> Self {
        Self { path, start, original_index, others, allowed, target: None }
    }

    /// Returns the dragged tab's document.
    pub(crate) const fn path(&self) -> &PathBuf {
        &self.path
    }

    /// Returns where the tab would land, once the press has become a drag.
    pub(crate) const fn target(&self) -> Option<usize> {
        self.target
    }

    /// Returns where the tab lands when the button is released now, if that is a different place.
    pub(crate) fn landing(&self) -> Option<usize> {
        self.target.filter(|target| *target != self.original_index)
    }

    /// Follows the pointer to `position`. The press becomes a drag once the pointer has moved far enough; a pointer
    /// further than `strip_height` above or below the press ends the drag along the strip.
    pub(crate) fn follow(&mut self, position: Point<Pixels>, strip_height: f32) -> TabDragStep {
        let vertical = f32::from((position.y - self.start.y).abs());
        if vertical > strip_height {
            return TabDragStep::LeftTheStrip;
        }
        let moved = f32::from((position.x - self.start.x).abs()).max(vertical);
        if self.target.is_some() || moved >= DRAG_THRESHOLD {
            let index = drop_index(&self.others, position);
            self.target = Some(index.clamp(*self.allowed.start(), *self.allowed.end()));
        }
        TabDragStep::Continues
    }
}

/// Returns where the other tabs than a pressed one, which is pinned when `is_pinned`, were drawn, in tab order. Each of `others` is whether that tab is pinned,
/// and where it was drawn unless it is hidden.
///
/// Hidden tabs have no place, so they are left out, with one exception: with a row of their own (DOCWELL-027) pinned tabs can be hidden while unpinned ones are
/// shown, and they come before those in tab order. For an unpinned tab they therefore count as standing where the last pinned tab that is drawn does.
pub(crate) fn other_tab_bounds(others: impl Iterator<Item = (bool, Option<Bounds<Pixels>>)>, is_pinned: bool) -> Vec<Bounds<Pixels>> {
    let mut bounds: Vec<Bounds<Pixels>> = Vec::new();
    for (is_other_pinned, drawn_at) in others {
        let hidden_before_the_unpinned = if is_other_pinned && !is_pinned { bounds.last().copied() } else { None };
        bounds.extend(drawn_at.or(hidden_before_the_unpinned));
    }
    bounds
}

/// Returns where a tab dropped at `pointer` lands among the other tabs, drawn at `others` in tab order: after every tab
/// of the rows above the pointer's row, and after the tabs of its row whose middle is left of the pointer.
pub(crate) fn drop_index(others: &[Bounds<Pixels>], pointer: Point<Pixels>) -> usize {
    let first_top = others.iter().map(Bounds::top).reduce(|first, top| if top < first { top } else { first });
    let Some(first_top) = first_top else { return 0 };
    let row_top = others.iter().map(Bounds::top).filter(|top| *top <= pointer.y).fold(first_top, |row_top, top| if top > row_top { top } else { row_top });
    others.iter().filter(|bounds| bounds.top() < row_top || (bounds.top() == row_top && bounds.center().x < pointer.x)).count()
}

#[cfg(test)]
#[path = "../tests/unit/tab_drag.rs"]
mod tests;
