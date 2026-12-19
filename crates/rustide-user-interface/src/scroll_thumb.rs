//! The [`ScrollThumb`] type.

/// Where the thumb of a scroll bar is in its track, in pixels from the track's start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollThumb {
    /// Where it starts.
    pub start: f32,
    /// How long it is.
    pub length: f32,
}

impl ScrollThumb {
    /// Returns the thumb in a track `track` long for content of which the share `visible_share` is visible, scrolled the part `position` of the way from its
    /// start, at 0, to its end, at 1. It is at least `minimum` long, so that it can be seen and grabbed, but never longer than the track or outside it.
    pub fn new(position: f32, visible_share: f32, track: f32, minimum: f32) -> Self {
        let track = track.max(0.0);
        let length = (track * visible_share).max(minimum).min(track);
        Self { start: (track - length) * position.clamp(0.0, 1.0), length }
    }

    /// Returns how far the content is scrolled, from 0 to 1, once the thumb is moved to start at `start` in its track `track` long.
    pub fn position_at(self, start: f32, track: f32) -> f32 {
        let room = track - self.length;
        if room <= 0.0 { 0.0 } else { (start / room).clamp(0.0, 1.0) }
    }

    /// Returns whether the thumb covers `point` of its track.
    pub fn contains(self, point: f32) -> bool {
        (self.start..=self.start + self.length).contains(&point)
    }
}

#[cfg(test)]
#[path = "../tests/unit/scroll_thumb.rs"]
mod tests;
