//! The [`DockNode`] type and the parts of a docking layout tree.

use crate::{MonitorId, SplitAxis, ToolWindowId};

/// The number of a tab group, unique within its layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub u32);

/// One node of the docked part of a layout.
#[derive(Debug, Clone, PartialEq)]
pub enum DockNode {
    /// The document well, in the middle of the main window. Every layout has exactly one.
    DocumentWell,
    /// A pane holding one or more tool windows as tabs.
    Group(ToolWindowGroup),
    /// Panes side by side or one above the other, with splitters between them.
    Split(DockSplit),
}

/// Panes side by side or one above the other.
#[derive(Debug, Clone, PartialEq)]
pub struct DockSplit {
    /// How the children are laid out.
    pub axis: SplitAxis,
    /// The children, in order, with their share of the space.
    pub children: Vec<SplitChild>,
}

/// A child of a split and its share of the split's space, relative to its siblings' weights.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitChild {
    /// The child.
    pub node: DockNode,
    /// Its share, relative to the sum of the siblings' weights.
    pub weight: f32,
}

/// A pane of tool windows shown as tabs (DOCK-005).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolWindowGroup {
    /// The group's number.
    pub id: GroupId,
    /// The tool windows, in tab order, including closed ones, which keep their place for when they are shown again, and those of a stored layout that nobody
    /// has registered, which keep it for when they exist again. [`crate::DockLayout::open_windows`] leaves both out.
    pub windows: Vec<ToolWindowId>,
    /// The tool window last selected.
    pub selected: Option<ToolWindowId>,
    /// Whether the group is auto-hidden to a tab on the main window's edge (DOCK-012).
    pub is_auto_hidden: bool,
}

/// A tool window group floating in its own window (DOCK-009), or as a panel inside the main window (DOCK-070).
#[derive(Debug, Clone, PartialEq)]
pub struct FloatingGroup {
    /// The group.
    pub group: ToolWindowGroup,
    /// Where its window is, in logical pixels of its monitor, or where its panel is in the main window.
    pub bounds: FloatingBounds,
    /// The monitor that its window is on; `None` when only the place is known.
    pub monitor: Option<MonitorId>,
    /// The size of the window of the desktop that the user has made of the panel, or `None` while it is one (DOCK-071). It says nothing where floating groups
    /// are windows of the desktop anyway.
    pub window_size: Option<FloatingWindowSize>,
}

/// The size of a window that was a panel inside the main window, in logical pixels (DOCK-071). Its place is not known, since the desktop does not tell it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatingWindowSize {
    /// The width.
    pub width: f32,
    /// The height.
    pub height: f32,
}

/// Where a floating window opens when nobody says where.
pub(crate) const FLOATING_ORIGIN: (f32, f32) = (200.0, 150.0);

/// The position and size of a floating window, in logical pixels on the screen, or in the main window when it is a panel there (DOCK-070).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatingBounds {
    /// The left edge.
    pub x: f32,
    /// The top edge.
    pub y: f32,
    /// The width.
    pub width: f32,
    /// The height.
    pub height: f32,
}

/// The sizes that a tool window slides into view with once the user has resized it, in logical pixels from border line to border line (DOCK-060). They are
/// apart from the size of its docked group, and the width is apart from the height.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct SlidOutSize {
    /// The width that it has at the left and the right edge of the main window.
    pub(crate) width: Option<f32>,
    /// The height that it has at the top and the bottom edge.
    pub(crate) height: Option<f32>,
}

impl SlidOutSize {
    /// The largest size that is kept, more than any main window has room for.
    pub(crate) const LARGEST: f32 = 65_535.0;

    /// Returns the size along `axis`.
    pub(crate) const fn along(self, axis: SplitAxis) -> Option<f32> {
        match axis {
            SplitAxis::Row => self.width,
            SplitAxis::Column => self.height,
        }
    }
}

impl DockNode {
    /// Returns the node at `path`, child indexes from this node.
    pub fn at(&self, path: &[usize]) -> Option<&Self> {
        let Some((first, rest)) = path.split_first() else { return Some(self) };
        match self {
            Self::Split(split) => split.children.get(*first)?.node.at(rest),
            Self::DocumentWell | Self::Group(_) => None,
        }
    }

    /// Returns the node at `path`, for changing it.
    pub(crate) fn at_mut(&mut self, path: &[usize]) -> Option<&mut Self> {
        let Some((first, rest)) = path.split_first() else { return Some(self) };
        match self {
            Self::Split(split) => split.children.get_mut(*first)?.node.at_mut(rest),
            Self::DocumentWell | Self::Group(_) => None,
        }
    }

    /// Returns the path of the first node for which `is_match` holds, depth first.
    pub fn find_path(&self, is_match: &impl Fn(&Self) -> bool) -> Option<Vec<usize>> {
        if is_match(self) {
            return Some(Vec::new());
        }
        let Self::Split(split) = self else { return None };
        split.children.iter().enumerate().find_map(|(index, child)| {
            child.node.find_path(is_match).map(|mut path| {
                path.insert(0, index);
                path
            })
        })
    }

    /// Returns every group in this subtree, depth first.
    pub fn groups(&self) -> Vec<&ToolWindowGroup> {
        match self {
            Self::DocumentWell => Vec::new(),
            Self::Group(group) => vec![group],
            Self::Split(split) => split.children.iter().flat_map(|child| child.node.groups()).collect(),
        }
    }

    /// Returns every group in this subtree, depth first, for changing it.
    pub(crate) fn groups_mut(&mut self) -> Vec<&mut ToolWindowGroup> {
        match self {
            Self::DocumentWell => Vec::new(),
            Self::Group(group) => vec![group],
            Self::Split(split) => split.children.iter_mut().flat_map(|child| child.node.groups_mut()).collect(),
        }
    }
}
