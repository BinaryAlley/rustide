//! The [`ListTab`] type.

use rustide_commands::CommandId;

use crate::window_commands::{SHOW_CONTAINERS, SHOW_IMAGES};

/// One of the two lists of the window (CONTAINERS-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ListTab {
    /// The containers of the engine.
    #[default]
    Containers,
    /// The images kept on this computer.
    Images,
}

impl ListTab {
    /// Both lists, in the order of their tabs.
    pub(crate) const ALL: [Self; 2] = [Self::Containers, Self::Images];

    /// Returns the name that the states give the list.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Containers => "containers",
            Self::Images => "images",
        }
    }

    /// Returns what the list's tab says.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Containers => "Containers",
            Self::Images => "Images",
        }
    }

    /// Returns the command that selects the list.
    pub(crate) const fn command(self) -> CommandId {
        match self {
            Self::Containers => SHOW_CONTAINERS,
            Self::Images => SHOW_IMAGES,
        }
    }
}
