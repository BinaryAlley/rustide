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
    /// Among the tabs of a tab group (its row of tabs, DOCK-074).
    Tab {
        /// The group.
        group: GroupId,
        /// The place that the tab has afterwards among the open ones, counted from 0. One beyond them is the last.
        place: usize,
    },
    /// Relative to the document area (a target of the cross over it, DOCK-056).
    Documents(GroupPosition),
}

/// Where a tool window goes relative to a tab group or to the document area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupPosition {
    /// Into it, as a tab (the center target).
    Center,
    /// Beside it, splitting its pane (an inner target).
    Inside(DockSide),
    /// Beside the split that holds the group, or beside the document area (an outer target).
    Outside(DockSide),
}

impl DockTarget {
    /// Returns whether a window can be docked to the target already (DOCK-056). The others are drawn in red, and [`DockLayout::dock`](crate::DockLayout::dock)
    /// refuses them.
    pub const fn is_implemented(self) -> bool {
        match self {
            Self::MainWindowEdge(_) | Self::Group { .. } | Self::Tab { .. } | Self::Documents(GroupPosition::Outside(_)) => true,
            Self::Documents(GroupPosition::Center | GroupPosition::Inside(_)) => false,
        }
    }

    /// Returns the tab group that the target is at, if it is at one.
    pub(crate) const fn group(self) -> Option<GroupId> {
        match self {
            Self::Group { group, .. } | Self::Tab { group, .. } => Some(group),
            Self::MainWindowEdge(_) | Self::Documents(_) => None,
        }
    }

    /// Returns the tab group whose tab a window becomes on the target, if it does, and the place of the tab among the open ones, which can be beyond the last.
    pub(crate) const fn tab_place(self) -> Option<(GroupId, usize)> {
        match self {
            Self::Group { group, position: GroupPosition::Center } => Some((group, usize::MAX)),
            Self::Tab { group, place } => Some((group, place)),
            Self::MainWindowEdge(_) | Self::Group { position: GroupPosition::Inside(_) | GroupPosition::Outside(_), .. } | Self::Documents(_) => None,
        }
    }

    /// Returns what dropping a window on the target does, in words for people, to begin a sentence with.
    pub(crate) const fn what_a_drop_does(self) -> &'static str {
        match self {
            Self::Documents(GroupPosition::Center) => "Docking as a tab among the documents",
            Self::Documents(GroupPosition::Inside(_)) => "Splitting the documents",
            Self::MainWindowEdge(_) | Self::Group { .. } | Self::Tab { .. } | Self::Documents(GroupPosition::Outside(_)) => "Docking there",
        }
    }

    /// Reads a target written as automation writes it: `edge:<side>`, `group:<number>:<position>`, `group:<number>:tab:<place>` or `documents:<position>`,
    /// where the position is `center`, `inside:<side>` or `outside:<side>`.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::InvalidTarget`] when `text` is none of these.
    pub fn parse(text: &str) -> Result<Self, DockingError> {
        let invalid = || DockingError::InvalidTarget { text: text.to_owned() };
        let parts: Vec<&str> = text.split(':').collect();
        let target = match parts.as_slice() {
            ["edge", name] => DockSide::from_name(name).map(Self::MainWindowEdge),
            ["group", number, "tab", place] => number.parse().ok().zip(place.parse().ok()).map(|(number, place)| Self::Tab { group: GroupId(number), place }),
            ["group", number, rest @ ..] => {
                number.parse().ok().zip(GroupPosition::parse(rest)).map(|(number, position)| Self::Group { group: GroupId(number), position })
            }
            ["documents", rest @ ..] => GroupPosition::parse(rest).map(Self::Documents),
            _ => None,
        };
        target.ok_or_else(invalid)
    }
}

impl GroupPosition {
    /// Every position: the center, the four inner ones and the four outer ones.
    pub(crate) const ALL: [Self; 9] = [
        Self::Center,
        Self::Inside(DockSide::Left),
        Self::Inside(DockSide::Top),
        Self::Inside(DockSide::Right),
        Self::Inside(DockSide::Bottom),
        Self::Outside(DockSide::Left),
        Self::Outside(DockSide::Top),
        Self::Outside(DockSide::Right),
        Self::Outside(DockSide::Bottom),
    ];

    /// Returns the position whose text has `parts` between its colons, as [`fmt::Display`] writes it.
    fn parse(parts: &[&str]) -> Option<Self> {
        match parts {
            ["center"] => Some(Self::Center),
            ["inside", name] => DockSide::from_name(name).map(Self::Inside),
            ["outside", name] => DockSide::from_name(name).map(Self::Outside),
            _ => None,
        }
    }
}

impl fmt::Display for GroupPosition {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Center => write!(formatter, "center"),
            Self::Inside(side) => write!(formatter, "inside:{}", side.name()),
            Self::Outside(side) => write!(formatter, "outside:{}", side.name()),
        }
    }
}

impl fmt::Display for DockTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MainWindowEdge(side) => write!(formatter, "edge:{}", side.name()),
            Self::Group { group, position } => write!(formatter, "group:{}:{position}", group.0),
            Self::Tab { group, place } => write!(formatter, "group:{}:tab:{place}", group.0),
            Self::Documents(position) => write!(formatter, "documents:{position}"),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/dock_target.rs"]
mod tests;
