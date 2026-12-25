//! The [`OpenMenu`] type.

use gpui::App;
use rustide_commands::MenuItem;

use crate::window_menus::{columns_menu, new_menu};

/// A menu of the toolbar of the Breakpoints window, which a command opens (BREAKPOINT-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenMenu {
    /// The menu of the button New.
    New,
    /// The menu of the button Show Columns (BREAKPOINT-061).
    Columns,
}

impl OpenMenu {
    /// Returns the rows of the menu as they are now.
    pub(crate) fn rows(self, app: &App) -> Vec<MenuItem> {
        match self {
            Self::New => new_menu(),
            Self::Columns => columns_menu(app),
        }
    }
}
