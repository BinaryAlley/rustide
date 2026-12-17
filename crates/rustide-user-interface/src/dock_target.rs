//! The [`DockTarget`] type: where a tool window is docked to.

use std::fmt;

use crate::{DockSide, DockingError, GroupId};

/// Where a dragged or moved tool window goes (DOCK-013 to DOCK-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DockTarget {
    /// Along an edge of the main window, outside every other pane (an edge target).
    MainWindowEdge(DockSide),
    /// Relative to a tab group (a target of the cross over that group's pane).
    Group {
        /// The group.
        group: GroupId,
        /// Where relative to it.
        position: GroupPosition,
    },
}

/// Where a tool window goes relative to a tab group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupPosition {
    /// Into the group, as a tab (the center target).
    Center,
    /// Beside the group, splitting its pane (an inner target).
    Inside(DockSide),
    /// Beside the split that holds the group (an outer target).
    Outside(DockSide),
}

impl DockTarget {
    /// Reads a target written as automation writes it: `edge:<side>`, `group:<number>:center`,
    /// `group:<number>:inside:<side>` or `group:<number>:outside:<side>`.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::InvalidTarget`] when `text` is none of these.
    pub fn parse(text: &str) -> Result<Self, DockingError> {
        let invalid = || DockingError::InvalidTarget { text: text.to_owned() };
        let parts: Vec<&str> = text.split(':').collect();
        let side = |name: &str| DockSide::from_name(name).ok_or_else(invalid);
        match parts.as_slice() {
            ["edge", name] => Ok(Self::MainWindowEdge(side(name)?)),
            ["group", number, rest @ ..] => {
                let group = GroupId(number.parse().map_err(|_| invalid())?);
                let position = match rest {
                    ["center"] => GroupPosition::Center,
                    ["inside", name] => GroupPosition::Inside(side(name)?),
                    ["outside", name] => GroupPosition::Outside(side(name)?),
                    _ => return Err(invalid()),
                };
                Ok(Self::Group { group, position })
            }
            _ => Err(invalid()),
        }
    }
}

impl fmt::Display for DockTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MainWindowEdge(side) => write!(formatter, "edge:{}", side.name()),
            Self::Group { group, position: GroupPosition::Center } => write!(formatter, "group:{}:center", group.0),
            Self::Group { group, position: GroupPosition::Inside(side) } => write!(formatter, "group:{}:inside:{}", group.0, side.name()),
            Self::Group { group, position: GroupPosition::Outside(side) } => write!(formatter, "group:{}:outside:{}", group.0, side.name()),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/dock_target.rs"]
mod tests;
