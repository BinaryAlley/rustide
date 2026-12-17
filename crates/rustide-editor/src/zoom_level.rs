//! The [`ZoomLevel`] type.

use std::fmt;

/// How large the editor draws its text, in percent of the normal size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ZoomLevel(u16);

impl ZoomLevel {
    /// The largest zoom.
    pub const MAXIMUM: Self = Self(400);
    /// The smallest zoom.
    pub const MINIMUM: Self = Self(20);
    /// The normal size.
    pub const NORMAL: Self = Self(100);
    /// The levels the zoom list offers and zooming in and out steps through.
    pub const PRESETS: [Self; 7] = [Self(20), Self(50), Self(70), Self(100), Self(150), Self(200), Self(400)];

    /// Creates a zoom of `percent`, kept between [`Self::MINIMUM`] and [`Self::MAXIMUM`].
    pub fn new(percent: u16) -> Self {
        Self(percent.clamp(Self::MINIMUM.0, Self::MAXIMUM.0))
    }

    /// Returns the zoom in percent.
    pub const fn get(self) -> u16 {
        self.0
    }

    /// Returns the zoom as a factor of the normal size.
    pub fn factor(self) -> f32 {
        f32::from(self.0) / 100.0
    }

    /// Returns the next larger preset, or this zoom at the largest.
    #[must_use]
    pub fn zoomed_in(self) -> Self {
        Self::PRESETS.into_iter().find(|preset| *preset > self).unwrap_or(Self::MAXIMUM)
    }

    /// Returns the next smaller preset, or this zoom at the smallest.
    #[must_use]
    pub fn zoomed_out(self) -> Self {
        Self::PRESETS.into_iter().rev().find(|preset| *preset < self).unwrap_or(Self::MINIMUM)
    }
}

impl Default for ZoomLevel {
    fn default() -> Self {
        Self::NORMAL
    }
}

impl fmt::Display for ZoomLevel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} %", self.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/zoom_level.rs"]
mod tests;
