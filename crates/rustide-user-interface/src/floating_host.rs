//! The [`FloatingHost`] type.

use gpui::App;

use crate::monitor::WAYLAND;

/// What floating tool windows are in (DOCK-070). The desktop decides it, once for as long as Rustide runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatingHost {
    /// Each floating group has a window of the desktop of its own (DOCK-009).
    OwnWindow,
    /// Floating groups are panels inside the main window, because the desktop does not tell a program the places of its windows. A window of its own could not
    /// be docked again by dragging there.
    MainWindow,
}

impl FloatingHost {
    /// Returns what floating tool windows are in on the desktop that `app` runs on.
    pub fn of(app: &App) -> Self {
        Self::of_desktop(app.compositor_name())
    }

    /// Returns the name that automation shows.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::OwnWindow => "own-windows",
            Self::MainWindow => "main-window",
        }
    }

    /// Returns what floating tool windows are in on the kind of desktop that gpui calls `name`.
    fn of_desktop(name: &str) -> Self {
        if name == WAYLAND { Self::MainWindow } else { Self::OwnWindow }
    }
}

#[cfg(test)]
#[path = "../tests/unit/floating_host.rs"]
mod tests;
