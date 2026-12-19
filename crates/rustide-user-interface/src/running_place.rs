//! The [`RunningPlace`] type.

use gpui::Pixels;

/// Where the groups of what runs stand in the status bar, from one drawing to the next (MAINWIN-047).
///
/// Each group is held at its distance from the right edge of the window from the moment it appears until it goes, so that nothing moves when the items at the
/// right change. It only gives way to the left when the space after it gets too small, and does not come back while the window keeps its width. A group that
/// appears while others are there stands at their left.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RunningPlace {
    /// The width of the window that the places belong to.
    window_width: Pixels,
    /// The groups, left to right.
    groups: Vec<RunningGroup>,
}

/// A group of what runs, and its place.
#[derive(Debug, Clone, PartialEq)]
struct RunningGroup {
    /// The group's identifier.
    id: &'static str,
    /// How far its right end is from the right edge of the window; `None` when it has had no room for any of its items so far.
    distance: Option<Pixels>,
}

/// The room that the groups of what runs are placed in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RunningRoom {
    /// The width of the window.
    pub window_width: Pixels,
    /// The width of the items at the right.
    pub right_width: Pixels,
    /// The space between these and a group that is the first to appear.
    pub first_gap: Pixels,
    /// The least space between them.
    pub smallest_gap: Pixels,
}

impl RunningPlace {
    /// Returns what orders the group `id` among those that show something now: a group that was not there at the last drawing comes before, that is at the left
    /// of, the others, which keep their order.
    pub(crate) fn position(&self, id: &str) -> Option<usize> {
        self.groups.iter().position(|group| group.id == id)
    }

    /// Returns how far the right end of the group `id` is from the right edge of the window, if it has a place.
    pub(crate) fn distance(&self, id: &str) -> Option<Pixels> {
        self.groups.iter().find(|group| group.id == id)?.distance
    }

    /// Returns the places of `groups` in `room`, which follow from where they stand now. `groups` are the groups that show something, left to right, with the
    /// width of each; it is 0 when none of its items has room.
    pub(crate) fn arranged(&self, groups: &[(&'static str, Pixels)], room: RunningRoom) -> Self {
        let is_held = self.window_width == room.window_width;
        let mut nearest = None;
        let mut arranged: Vec<RunningGroup> = Vec::with_capacity(groups.len());
        for (id, width) in groups.iter().rev() {
            let held = self.distance(id).filter(|_| is_held);
            if *width <= Pixels::ZERO {
                arranged.push(RunningGroup { id, distance: held });
                continue;
            }
            let least = nearest.unwrap_or(room.right_width + room.smallest_gap);
            let wanted = held.unwrap_or_else(|| nearest.unwrap_or(room.right_width + room.first_gap));
            let distance = wanted.max(least);
            nearest = Some(distance + *width);
            arranged.push(RunningGroup { id, distance: Some(distance) });
        }
        arranged.reverse();
        Self { window_width: room.window_width, groups: arranged }
    }
}

#[cfg(test)]
#[path = "../tests/unit/running_place.rs"]
mod tests;
