//! The [`HeldScrollBar`] type.

use gpui::{Along as _, Axis, Bounds, Pixels, Point};

use crate::{ScrollBarSizes, ScrollDirection, ScrollExtent, ScrollMovement};

/// The part of a scroll bar that was pressed. Distances are counted from the start of the bar.
#[derive(Debug, Clone, Copy, PartialEq)]
enum HeldPart {
    /// An arrow.
    Arrow {
        /// Where it points.
        direction: ScrollDirection,
        /// Whether the pointer is over it. The scrolling rests while it is not.
        is_over: bool,
    },
    /// The track beside the thumb.
    Track {
        /// Which side of the thumb was pressed.
        direction: ScrollDirection,
        /// Where the pointer is.
        pointer: f32,
    },
    /// The thumb.
    Thumb {
        /// How far from its start it was grabbed.
        grabbed_at: f32,
    },
}

/// A scroll bar while the button that pressed it is held: which part of it was pressed, and what that asks for (SCROLLBAR-010 to SCROLLBAR-013).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HeldScrollBar {
    /// The direction in which the bar scrolls.
    axis: Axis,
    /// Where the bar was in the window when it was pressed.
    place: Bounds<Pixels>,
    /// How large its parts are.
    sizes: ScrollBarSizes,
    /// What was pressed.
    part: HeldPart,
}

impl HeldScrollBar {
    /// Returns what a press at `position` in the window holds on the bar at `place`, which scrolls along `axis`, while `extent` is how far that is scrolled.
    pub(crate) fn pressed(position: Point<Pixels>, place: Bounds<Pixels>, axis: Axis, sizes: ScrollBarSizes, extent: ScrollExtent) -> Self {
        let pointer = f32::from(position.along(axis) - place.origin.along(axis));
        let track = sizes.track(f32::from(place.size.along(axis)));
        let thumb = sizes.thumb(extent, track);
        let part = if pointer < track.start {
            HeldPart::Arrow { direction: ScrollDirection::Back, is_over: true }
        } else if pointer >= track.end() {
            HeldPart::Arrow { direction: ScrollDirection::Onward, is_over: true }
        } else if thumb.contains(pointer - track.start) {
            HeldPart::Thumb { grabbed_at: pointer - track.start - thumb.start }
        } else {
            let direction = if pointer - track.start < thumb.start { ScrollDirection::Back } else { ScrollDirection::Onward };
            HeldPart::Track { direction, pointer }
        };
        Self { axis, place, sizes, part }
    }

    /// Returns what the press asks for at once, and again and again while it is held; `None` for the thumb, which waits for the pointer to move.
    pub(crate) const fn first_movement(&self) -> Option<ScrollMovement> {
        match self.part {
            HeldPart::Arrow { direction, .. } => Some(ScrollMovement::Step(direction)),
            HeldPart::Track { direction, .. } => Some(ScrollMovement::Page(direction)),
            HeldPart::Thumb { .. } => None,
        }
    }

    /// Returns what holding the button asks for now, or `None` while it rests: the pointer is off the arrow, or the thumb has come to it.
    pub(crate) fn next_movement(&self, extent: ScrollExtent) -> Option<ScrollMovement> {
        let is_resting = match self.part {
            HeldPart::Arrow { is_over, .. } => !is_over,
            HeldPart::Track { direction, pointer } => {
                let track = self.sizes.track(self.length());
                let (thumb, along_track) = (self.sizes.thumb(extent, track), pointer - track.start);
                match direction {
                    ScrollDirection::Back => along_track >= thumb.start,
                    ScrollDirection::Onward => along_track <= thumb.start + thumb.length,
                }
            }
            HeldPart::Thumb { .. } => true,
        };
        self.first_movement().filter(|_| !is_resting)
    }

    /// Takes the pointer to `position` in the window, and returns where the thumb goes when that is held, while `extent` is how far the bar's list is scrolled.
    pub(crate) fn follow(&mut self, position: Point<Pixels>, extent: Option<ScrollExtent>) -> Option<ScrollMovement> {
        let along_bar = f32::from(position.along(self.axis) - self.place.origin.along(self.axis));
        let track = self.sizes.track(self.length());
        match &mut self.part {
            HeldPart::Arrow { direction, is_over } => {
                let is_beside_track = match direction {
                    ScrollDirection::Back => along_bar < track.start,
                    ScrollDirection::Onward => along_bar >= track.end(),
                };
                *is_over = is_beside_track && self.place.contains(&position);
                None
            }
            HeldPart::Track { pointer, .. } => {
                *pointer = along_bar;
                None
            }
            HeldPart::Thumb { grabbed_at } => {
                let thumb = self.sizes.thumb(extent?, track);
                Some(ScrollMovement::To(thumb.position_at(along_bar - track.start - *grabbed_at, track.length)))
            }
        }
    }

    /// Returns whether the thumb is held.
    pub(crate) const fn holds_thumb(&self) -> bool {
        matches!(self.part, HeldPart::Thumb { .. })
    }

    /// Returns whether the arrow that points in `direction` is held, also while the pointer is off it.
    pub(crate) fn holds_arrow(&self, direction: ScrollDirection) -> bool {
        matches!(self.part, HeldPart::Arrow { direction: held, .. } if held == direction)
    }

    /// Returns how long the bar is.
    fn length(&self) -> f32 {
        f32::from(self.place.size.along(self.axis))
    }
}

#[cfg(test)]
#[path = "../tests/unit/held_scroll_bar.rs"]
mod tests;
