//! The [`ScrollTrack`] type.

/// The part of a scroll bar between its arrows, which has the thumb and the marks, in pixels from the start of the bar (SCROLLBAR-002).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollTrack {
    /// Where it begins.
    pub start: f32,
    /// How long it is; 0 where the arrows take the whole bar.
    pub length: f32,
}

impl ScrollTrack {
    /// Returns the track of a bar `length` long whose arrows take `first_arrow` at its start and `last_arrow` at its end, 0 where there is none. In a bar too
    /// short for them neither gets more than half of it (SCROLLBAR-003).
    pub fn between(first_arrow: f32, last_arrow: f32, length: f32) -> Self {
        let half = length.max(0.0) / 2.0;
        let start = first_arrow.min(half);
        Self { start, length: (length - start - last_arrow.min(half)).max(0.0) }
    }

    /// Returns how far from the start of the bar it ends.
    pub fn end(self) -> f32 {
        self.start + self.length
    }
}

#[cfg(test)]
#[path = "../tests/unit/scroll_track.rs"]
mod tests;
