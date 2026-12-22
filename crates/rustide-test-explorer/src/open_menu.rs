//! The [`OpenMenu`] type.

use rustide_commands::MenuItem;

use crate::test_commands::{context_menu, options_menu, playlist_menu, run_menu};

/// A menu of the Test Explorer's window, which a command opens (TESTEXP-113).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenMenu {
    /// The menu of the Run button (TESTEXP-030).
    Run,
    /// The menu of the Open Playlist File button (TESTEXP-002).
    Playlist,
    /// The menu of the Options button (TESTEXP-070).
    Options,
    /// The context menu of a row (TESTEXP-060). `is_for_group` says whether the row is a group.
    Context {
        /// Whether the row is a group, whose menu has Expand and Collapse.
        is_for_group: bool,
    },
}

impl OpenMenu {
    /// Returns the name of the menu in the window's state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Playlist => "playlist",
            Self::Options => "options",
            Self::Context { .. } => "context",
        }
    }

    /// Returns the rows of the menu.
    pub(crate) fn rows(self) -> Vec<MenuItem> {
        match self {
            Self::Run => run_menu(),
            Self::Playlist => playlist_menu(),
            Self::Options => options_menu(),
            Self::Context { is_for_group } => context_menu(is_for_group),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/open_menu.rs"]
mod tests;
