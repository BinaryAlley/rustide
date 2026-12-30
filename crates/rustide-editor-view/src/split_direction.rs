//! The [`SplitDirection`] type.

use gpui::{Bounds, Pixels, Point};

use crate::split_editor::SplitPane;

/// How the two panes of a split editor lie beside each other (SPLIT-026). Everything that differs between the two ways follows from it: along which axis the
/// divider moves, and what the panes are called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SplitDirection {
    /// One above the other: an upper and a lower pane.
    Stacked,
    /// One beside the other: a left and a right pane.
    SideBySide,
}

impl SplitDirection {
    /// Returns what commands and the state call the direction.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Stacked => "stacked",
            Self::SideBySide => "side-by-side",
        }
    }

    /// Returns the direction that is called `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        [Self::Stacked, Self::SideBySide].into_iter().find(|direction| direction.name() == name)
    }

    /// Returns the two panes, the one above or left of the divider first.
    pub(crate) const fn panes(self) -> [SplitPane; 2] {
        match self {
            Self::Stacked => [SplitPane::Upper, SplitPane::Lower],
            Self::SideBySide => [SplitPane::Left, SplitPane::Right],
        }
    }

    /// Returns the pane that is new when an editor is split: the one at the button that splits it (SPLIT-005, SPLIT-029).
    pub(crate) const fn new_pane(self) -> SplitPane {
        match self {
            Self::Stacked => SplitPane::Upper,
            Self::SideBySide => SplitPane::Right,
        }
    }

    /// Returns what the state calls the share of the first pane (SPLIT-021, SPLIT-036).
    pub(crate) const fn share_field(self) -> &'static str {
        match self {
            Self::Stacked => "upperShare",
            Self::SideBySide => "leftShare",
        }
    }

    /// Returns how far `position` is along the axis on which the divider moves.
    pub(crate) const fn along(self, position: Point<Pixels>) -> Pixels {
        match self {
            Self::Stacked => position.y,
            Self::SideBySide => position.x,
        }
    }

    /// Returns where `bounds` begins on that axis, and how long it is there.
    pub(crate) const fn extent(self, bounds: Bounds<Pixels>) -> (Pixels, Pixels) {
        match self {
            Self::Stacked => (bounds.origin.y, bounds.size.height),
            Self::SideBySide => (bounds.origin.x, bounds.size.width),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/split_direction.rs"]
mod tests;
