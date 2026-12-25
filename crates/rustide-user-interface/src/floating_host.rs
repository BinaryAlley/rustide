//! The [`FloatingHost`] type.

use gpui::App;

use crate::monitor::WAYLAND;

/// What floating tool windows are in (DOCK-070). The desktop decides what they are in at first, once for as long as Rustide runs. Where that is the main
/// window, the user can make a window of a single group and a panel again (DOCK-071), so that this also says what one group is in.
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

    /// Returns the name that automation shows for what all floating groups are in at first.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::OwnWindow => "own-windows",
            Self::MainWindow => "main-window",
        }
    }

    /// Returns the name that automation shows for what one floating group is in.
    pub(crate) const fn name_for_group(self) -> &'static str {
        match self {
            Self::OwnWindow => "own-window",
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
