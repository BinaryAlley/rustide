//! The [`StoredMainWindow`] type.

use gpui::{App, Bounds, Pixels, WindowBounds, px, size};
use rustide_platform::title_bar_height;
use serde::Deserialize as _;
use serde_json::Value;

use crate::{ActiveTheme, FloatingBounds, MainWindowPlace, Monitor, stored_place::StoredPlace, window_placing::to_bounds};

/// The size and place of the main window, as the file of the window layout has them (ADR 0008).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct StoredMainWindow {
    /// Where the window is when it is not maximized.
    #[serde(flatten)]
    place: StoredPlace,
    /// Whether it is maximized.
    #[serde(default, rename = "isMaximized")]
    is_maximized: bool,
}

/// Where the main window opens.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MainWindowOpening {
    /// Its size and place, and whether it is maximized.
    pub(crate) bounds: WindowBounds,
    /// The monitor whose logical pixels these are, if places can be chosen.
    pub(crate) monitor: Option<Monitor>,
}

impl StoredMainWindow {
    /// Returns what is kept of `place`. One without a monitor is only kept as a place when `can_choose_places`.
    pub(crate) fn new(place: &MainWindowPlace, can_choose_places: bool) -> Self {
        Self { place: StoredPlace::new(place.bounds, place.monitor.as_ref(), can_choose_places), is_maximized: place.is_maximized }
    }

    /// Returns what `section` of the file says.
    ///
    /// # Errors
    ///
    /// Returns what makes it impossible (DOCK-052).
    pub(crate) fn read(section: &Value) -> Result<Self, String> {
        Self::deserialize(section).map_err(|error| error.to_string())
    }

    /// Returns the place of the window, whose opening has the bounds `shown`. They count where only the size was kept.
    pub(crate) fn main_window_place(&self, shown: Bounds<Pixels>) -> MainWindowPlace {
        let (x, y) = self.place.corner().unwrap_or_else(|| (f32::from(shown.left()), f32::from(shown.top())));
        let (width, height) = self.place.size();
        MainWindowPlace { bounds: FloatingBounds { x, y, width, height }, monitor: self.place.monitor(), is_maximized: self.is_maximized }
    }

    /// Returns where the window opens now: where it was, if its upper edge can be reached there, otherwise inside of the nearest monitor (DOCK-051), and in the
    /// middle of the first monitor when only its size is known.
    pub(crate) fn opening(&self, app: &App) -> MainWindowOpening {
        let (width, height) = self.place.size();
        let monitors = Monitor::all(app);
        let reachable = self.place.corner().and_then(|(x, y)| self.reachable(FloatingBounds { x, y, width, height }, &monitors, app));
        let (bounds, monitor) = reachable
            .map_or_else(|| (Bounds::centered(None, size(px(width), px(height)), app), None), |(monitor, place)| (to_bounds(place), Some(monitor.clone())));
        MainWindowOpening { bounds: if self.is_maximized { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) }, monitor }
    }

    /// Returns where the content of the window can be when it was at `stored`, and on which of `monitors`.
    fn reachable<'monitors>(&self, stored: FloatingBounds, monitors: &'monitors [Monitor], app: &App) -> Option<(&'monitors Monitor, FloatingBounds)> {
        let named = self.place.monitor();
        let counted_on = Monitor::at(stored, named.as_ref(), monitors)?;
        // Windows draws the title bar above the content. Elsewhere the window is moved by what is at its upper edge.
        let drawn_above = title_bar_height(u64::from(counted_on.display));
        let title_height = drawn_above.unwrap_or_else(|| ActiveTheme::of(app).metrics.menu_strip_height.get());
        let above = drawn_above.unwrap_or_default();
        let whole = FloatingBounds { y: stored.y - above, height: stored.height + above, ..stored };
        let (monitor, place) = Monitor::reachable(whole, named.as_ref(), title_height, monitors)?;
        Some((monitor, FloatingBounds { y: place.y + above, height: place.height - above, ..place }))
    }
}

#[cfg(test)]
#[path = "../tests/unit/stored_main_window.rs"]
mod tests;
