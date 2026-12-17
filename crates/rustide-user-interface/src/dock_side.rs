//! The [`DockSide`] and [`SplitAxis`] types.

/// A side of a pane or of the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DockSide {
    /// The left side.
    Left,
    /// The top side.
    Top,
    /// The right side.
    Right,
    /// The bottom side.
    Bottom,
}

/// How a split lays out its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SplitAxis {
    /// Side by side, left to right.
    Row,
    /// One above the other, top to bottom.
    Column,
}

impl DockSide {
    /// Every side, in the order the main window's edges are listed.
    pub const ALL: [Self; 4] = [Self::Left, Self::Top, Self::Right, Self::Bottom];

    /// Returns the axis of a split that puts a pane on this side of another.
    pub const fn axis(self) -> SplitAxis {
        match self {
            Self::Left | Self::Right => SplitAxis::Row,
            Self::Top | Self::Bottom => SplitAxis::Column,
        }
    }

    /// Returns whether a pane on this side comes first in its split.
    pub const fn comes_first(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }

    /// Returns the side's name as automation writes it: `left`, `top`, `right` or `bottom`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }

    /// Returns the side named `name`, as [`Self::name`] writes it.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|side| side.name() == name)
    }
}

#[cfg(test)]
#[path = "../tests/unit/dock_side.rs"]
mod tests;
