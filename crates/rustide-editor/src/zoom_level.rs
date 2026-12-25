//! The [`ZoomLevel`] type.

use std::fmt;

use crate::ZoomLevelError;

/// How large the editor draws its text, in percent of the normal size. It is within the limits also when it was read from the settings file (EDITOR-141).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u16", into = "u16")]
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
    /// How far one notch of Ctrl and the mouse wheel changes the zoom, in percentage points (EDITOR-044).
    pub const WHEEL_STEP: i16 = 10;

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

    /// Returns the zoom a person typed in the zoom box: a whole number of percent from 20 to 400, written with or
    /// without a percent sign, such as "150%", "150 %" or "150", spaces around it ignored; `None` for anything else
    /// (EDITOR-042).
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        let number = trimmed.strip_suffix('%').map_or(trimmed, str::trim_end);
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        Self::try_from(number.parse::<u16>().ok()?).ok()
    }

    /// Returns this zoom changed by `points` percentage points, kept between [`Self::MINIMUM`] and [`Self::MAXIMUM`].
    #[must_use]
    pub fn stepped(self, points: i16) -> Self {
        let percent = i32::from(self.0).saturating_add(i32::from(points));
        let kept = percent.clamp(i32::from(Self::MINIMUM.0), i32::from(Self::MAXIMUM.0));
        Self(u16::try_from(kept).unwrap_or(Self::NORMAL.0))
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

impl From<ZoomLevel> for u16 {
    fn from(zoom: ZoomLevel) -> Self {
        zoom.get()
    }
}

impl TryFrom<u16> for ZoomLevel {
    type Error = ZoomLevelError;

    fn try_from(percent: u16) -> Result<Self, Self::Error> {
        if !(Self::MINIMUM.0..=Self::MAXIMUM.0).contains(&percent) {
            return Err(ZoomLevelError { percent, smallest: Self::MINIMUM.0, largest: Self::MAXIMUM.0 });
        }
        Ok(Self(percent))
    }
}

#[cfg(test)]
#[path = "../tests/unit/zoom_level.rs"]
mod tests;
