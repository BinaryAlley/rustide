//! The [`ScrollMovement`] type.

/// Which way a scroll bar scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollDirection {
    /// Up, or to the left.
    Back,
    /// Down, or to the right.
    Onward,
}

impl ScrollDirection {
    /// Returns -1 for back and 1 for onward, to multiply a distance with.
    pub const fn sign(self) -> f32 {
        match self {
            Self::Back => -1.0,
            Self::Onward => 1.0,
        }
    }

    /// Returns `count` this way: negative for back.
    pub fn of_count(self, count: usize) -> isize {
        let distance = isize::try_from(count).unwrap_or(isize::MAX);
        match self {
            Self::Back => distance.saturating_neg(),
            Self::Onward => distance,
        }
    }
}

/// What the mouse asks for on a scroll bar (SCROLLBAR-010 to SCROLLBAR-013).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollMovement {
    /// One step, for a press on an arrow.
    Step(ScrollDirection),
    /// One page, for a press beside the thumb.
    Page(ScrollDirection),
    /// To this part of the way from the start, at 0, to the end, at 1, for the thumb that is dragged.
    To(f32),
}

#[cfg(test)]
#[path = "../tests/unit/scroll_movement.rs"]
mod tests;
