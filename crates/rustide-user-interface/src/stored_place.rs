//! The [`StoredPlace`] type.

use crate::{FloatingBounds, MonitorId};

/// The place of a window as the file of the window layout has it: whole logical pixels, and the monitor that they count on (ADR 0008).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct StoredPlace {
    /// The left edge; it is missing where the desktop does not say where windows are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x: Option<WholePixels>,
    /// The top edge, with the left one or not at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y: Option<WholePixels>,
    /// The width.
    width: Length,
    /// The height.
    height: Length,
    /// The monitor, if it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    monitor: Option<String>,
}

impl StoredPlace {
    /// Returns what is kept of a window at `bounds` of `monitor`. Without one, the place is only kept when `can_choose_places`, as a program cannot under
    /// Wayland.
    pub(crate) fn new(bounds: FloatingBounds, monitor: Option<&MonitorId>, can_choose_places: bool) -> Self {
        let is_placed = monitor.is_some() || can_choose_places;
        let position = |edge: f32| is_placed.then(|| WholePixels::from(f64::from(edge)));

        Self {
            x: position(bounds.x),
            y: position(bounds.y),
            width: Length::new(bounds.width),
            height: Length::new(bounds.height),
            monitor: monitor.map(|id| id.as_str().to_owned()),
        }
    }

    /// Returns the width and the height, which are above zero.
    pub(crate) const fn size(&self) -> (f32, f32) {
        (self.width.get(), self.height.get())
    }

    /// Returns the left and the top edge, if they are known.
    pub(crate) fn corner(&self) -> Option<(f32, f32)> {
        self.x.zip(self.y).map(|(x, y)| (x.get(), y.get()))
    }

    /// Returns the monitor, if it is known.
    pub(crate) fn monitor(&self) -> Option<MonitorId> {
        self.monitor.as_deref().map(MonitorId::new)
    }
}

/// A number of whole logical pixels. Fractions in the file are rounded.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "f64", into = "i64")]
struct WholePixels(f64);

impl WholePixels {
    /// Returns the number.
    #[expect(clippy::cast_possible_truncation, reason = "a monitor has far fewer pixels than the 2^24 up to which every whole number has a float of this size")]
    const fn get(self) -> f32 {
        self.0 as f32
    }
}

impl From<f64> for WholePixels {
    fn from(pixels: f64) -> Self {
        Self(pixels.round())
    }
}

impl From<WholePixels> for i64 {
    #[expect(clippy::cast_possible_truncation, reason = "the number is whole, and a float cast to an integer saturates")]
    fn from(pixels: WholePixels) -> Self {
        pixels.0 as Self
    }
}

/// A number of whole logical pixels that is above zero.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "f64", into = "i64")]
pub(crate) struct Length(WholePixels);

impl Length {
    /// Creates the whole number of pixels that is nearest to `pixels`, and at least 1.
    pub(crate) fn new(pixels: f32) -> Self {
        Self(WholePixels::from(f64::from(pixels).max(1.0)))
    }

    /// Returns the number.
    pub(crate) const fn get(self) -> f32 {
        self.0.get()
    }
}

impl TryFrom<f64> for Length {
    type Error = String;

    fn try_from(pixels: f64) -> Result<Self, String> {
        if pixels > 0.0 { Ok(Self(WholePixels::from(pixels.max(1.0)))) } else { Err(format!("a window has a side of {pixels} pixels")) }
    }
}

impl From<Length> for i64 {
    fn from(length: Length) -> Self {
        length.0.into()
    }
}

#[cfg(test)]
#[path = "../tests/unit/stored_place.rs"]
mod tests;
