//! The [`MainWindowPlace`] type.

use gpui::WindowBounds;

use crate::{FloatingBounds, MonitorId, window_placing::to_place};

/// The size and place of the main window, as they are kept over a restart (MAINWIN-051).
#[derive(Debug, Clone, PartialEq)]
pub struct MainWindowPlace {
    /// Where the window is, or was before it was maximized.
    pub bounds: FloatingBounds,
    /// The monitor that `bounds` counts on, if it is known.
    pub monitor: Option<MonitorId>,
    /// Whether the window is maximized.
    pub is_maximized: bool,
}

impl MainWindowPlace {
    /// Returns what is kept once the window was `seen` on `monitor`, after it was at `before`. A window that is maximized or full screen has no place of its
    /// own: some systems say then that it is as large as the monitor. Full screen is not kept, so nothing changes with it.
    pub fn after(before: Option<&Self>, seen: WindowBounds, monitor: Option<MonitorId>) -> Self {
        match (before, seen) {
            (Some(before), WindowBounds::Maximized(_)) => Self { is_maximized: true, ..before.clone() },
            (Some(before), WindowBounds::Fullscreen(_)) => before.clone(),
            (None, WindowBounds::Maximized(bounds)) => Self { bounds: to_place(bounds), monitor, is_maximized: true },
            (_, WindowBounds::Windowed(bounds)) | (None, WindowBounds::Fullscreen(bounds)) => Self { bounds: to_place(bounds), monitor, is_maximized: false },
        }
    }
}
