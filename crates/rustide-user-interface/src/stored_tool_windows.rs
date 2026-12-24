//! The [`StoredToolWindows`] type.

use std::collections::BTreeMap;

use serde::Deserialize as _;
use serde_json::Value;

use crate::{
    DockLayout, DockNode, DockSplit, FloatingBounds, FloatingGroup, FloatingWindowSize, GroupId, SplitAxis, SplitChild, ToolWindowGroup, ToolWindowId,
    dock_node::{FLOATING_ORIGIN, SlidOutSize},
    share_number,
    stored_place::{Length, StoredPlace},
};

/// Where the tool windows are, as the file of the window layout has it (ADR 0008, point 4). Nothing in it refers to anything by a number.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct StoredToolWindows {
    /// The docked panes and the documents.
    docked: StoredNode,
    /// The windows that tool windows float in.
    #[serde(default)]
    floating: Vec<StoredFloatingGroup>,
    /// The closed tool windows, which still stand in the group that they come back to.
    #[serde(default)]
    closed: Vec<String>,
    /// The sizes that tool windows slide into view with, for those that the user has resized (DOCK-060).
    #[serde(default, rename = "slidOutSizes", skip_serializing_if = "BTreeMap::is_empty")]
    slid_out_sizes: BTreeMap<String, StoredSlidOutSize>,
}

/// The sizes that a tool window slides into view with.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
struct StoredSlidOutSize {
    /// The width at the left and the right edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<Length>,
    /// The height at the top and the bottom edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height: Option<Length>,
}

/// A part of the docked layout.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum StoredNode {
    /// Panes side by side or one above the other.
    Split {
        /// How they are laid out.
        axis: StoredAxis,
        /// The panes, in order.
        children: Vec<StoredChild>,
    },
    /// The documents.
    Documents,
    /// A pane of tool windows.
    Group(StoredGroup),
}

/// How a split lays out its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum StoredAxis {
    /// Side by side.
    Row,
    /// One above the other.
    Column,
}

/// A part of a split.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct StoredChild {
    /// The part of the room of the split that it has when all of them can be seen.
    share: f64,
    /// What is there.
    node: StoredNode,
}

/// A pane of tool windows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredGroup {
    /// The tool windows, in the order of their tabs.
    #[serde(default)]
    windows: Vec<String>,
    /// The tab that was selected last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selected: Option<String>,
    /// Whether the group is hidden to a tab at the edge of the main window.
    #[serde(default)]
    is_auto_hidden: bool,
    /// The floating tool windows that Dock puts back here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    last_docked_here: Vec<String>,
}

/// A window that tool windows float in.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct StoredFloatingGroup {
    /// The tool windows, in the order of their tabs.
    windows: Vec<String>,
    /// The tab that was selected last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selected: Option<String>,
    /// Where the window is.
    #[serde(flatten)]
    place: StoredPlace,
    /// The size of the window that the user has made of the panel (DOCK-071).
    #[serde(default, rename = "ownWindow", skip_serializing_if = "Option::is_none")]
    own_window: Option<StoredWindowSize>,
}

/// The size of a window whose place the desktop does not tell.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
struct StoredWindowSize {
    /// The width.
    width: Length,
    /// The height.
    height: Length,
}

impl StoredToolWindows {
    /// Returns what is kept of `layout`. A place without a monitor is only kept when `can_choose_places`.
    pub(crate) fn of(layout: &DockLayout, can_choose_places: bool) -> Self {
        Self {
            docked: stored_node(layout.root(), layout),
            floating: layout.floating().iter().map(|floating| stored_floating_group(floating, can_choose_places)).collect(),
            closed: names(layout.closed()),
            slid_out_sizes: layout.slid_out_sizes().iter().map(|(id, size)| (id.to_string(), StoredSlidOutSize::from(*size))).collect(),
        }
    }

    /// Returns the layout that `section` of the file describes. It knows every tool window in it only as one that is not there, until a feature registers it.
    ///
    /// # Errors
    ///
    /// Returns what makes the layout impossible (DOCK-052).
    pub(crate) fn read(section: &Value) -> Result<DockLayout, String> {
        let stored = Self::deserialize(section).map_err(|error| error.to_string())?;
        let mut reader = Reader::default();
        let root = reader.node(stored.docked)?;
        if reader.document_area_count != 1 {
            return Err(format!("the layout has {} document areas", reader.document_area_count));
        }
        let floating = stored.floating.into_iter().map(|group| reader.floating_group(group)).collect::<Result<Vec<_>, String>>()?;
        let closed = stored.closed.iter().filter_map(|name| reader.known.get(name.as_str()).copied()).collect();
        let last_docked = reader.last_docked.iter().filter_map(|(name, group)| Some((*reader.known.get(name.as_str())?, *group))).collect();
        let slid_out_sizes = stored.slid_out_sizes.iter().filter_map(|(name, size)| Some((*reader.known.get(name.as_str())?, (*size).into()))).collect();
        Ok(DockLayout::restored(root, floating, closed, last_docked, slid_out_sizes))
    }
}

impl From<SlidOutSize> for StoredSlidOutSize {
    fn from(size: SlidOutSize) -> Self {
        Self { width: size.width.map(Length::new), height: size.height.map(Length::new) }
    }
}

impl From<StoredSlidOutSize> for SlidOutSize {
    fn from(stored: StoredSlidOutSize) -> Self {
        let size = |length: Option<Length>| length.map(|length| length.get().min(Self::LARGEST));
        Self { width: size(stored.width), height: size(stored.height) }
    }
}

/// Turns what is stored into the parts of a layout, and finds what cannot be.
#[derive(Debug, Default)]
struct Reader {
    /// How many groups there are so far.
    group_count: u32,
    /// How many document areas there are so far.
    document_area_count: usize,
    /// Every tool window so far, by its name.
    known: BTreeMap<&'static str, ToolWindowId>,
    /// The group where each tool window was docked last, by its name.
    last_docked: BTreeMap<String, GroupId>,
}

impl Reader {
    /// Returns the part of the docked layout that `stored` is.
    fn node(&mut self, stored: StoredNode) -> Result<DockNode, String> {
        match stored {
            StoredNode::Documents => {
                self.document_area_count += 1;
                Ok(DockNode::DocumentWell)
            }
            StoredNode::Group(group) => self.docked_group(group).map(DockNode::Group),
            StoredNode::Split { axis, children } => self.split(axis, children).map(DockNode::Split),
        }
    }

    /// Returns the split of `children` along `axis`.
    fn split(&mut self, axis: StoredAxis, children: Vec<StoredChild>) -> Result<DockSplit, String> {
        if children.len() < 2 {
            return Err(format!("a split has {} children", children.len()));
        }
        let total: f64 = children.iter().map(|child| child.share).sum();
        let children = children.into_iter().map(|child| {
            let weight = to_weight(child.share / total);
            // A share that is not above zero leaves no room, and one beside which nothing else counts leaves none for the others.
            if !(child.share > 0.0 && weight > 0.0) {
                return Err(format!("a part of a split has the share {}", child.share));
            }
            Ok(SplitChild { node: self.node(child.node)?, weight })
        });
        let axis = match axis {
            StoredAxis::Row => SplitAxis::Row,
            StoredAxis::Column => SplitAxis::Column,
        };
        Ok(DockSplit { axis, children: children.collect::<Result<Vec<_>, String>>()? })
    }

    /// Returns the docked group that `stored` is.
    fn docked_group(&mut self, stored: StoredGroup) -> Result<ToolWindowGroup, String> {
        let group = self.group(stored.windows, stored.selected.as_deref(), stored.is_auto_hidden)?;
        for name in stored.last_docked_here {
            if self.last_docked.contains_key(&name) {
                return Err(format!("the tool window {name} was docked last at two places"));
            }
            self.last_docked.insert(name, group.id);
        }
        Ok(group)
    }

    /// Returns the floating group that `stored` is.
    fn floating_group(&mut self, stored: StoredFloatingGroup) -> Result<FloatingGroup, String> {
        if stored.windows.is_empty() {
            return Err("a floating window has no tool window in it".to_owned());
        }
        let (width, height) = stored.place.size();
        let (x, y) = stored.place.corner().unwrap_or(FLOATING_ORIGIN);
        let group = self.group(stored.windows, stored.selected.as_deref(), false)?;
        let window_size = stored.own_window.map(|size| FloatingWindowSize { width: size.width.get(), height: size.height.get() });
        Ok(FloatingGroup { group, bounds: FloatingBounds { x, y, width, height }, monitor: stored.place.monitor(), window_size })
    }

    /// Returns a group with the tabs `windows`. When `selected` is none of them, none is selected, and the group shows the first one.
    fn group(&mut self, windows: Vec<String>, selected: Option<&str>, is_auto_hidden: bool) -> Result<ToolWindowGroup, String> {
        let mut tabs = Vec::with_capacity(windows.len());
        for name in windows {
            if self.known.contains_key(name.as_str()) {
                return Err(format!("the tool window {name} is at two places"));
            }
            let id = ToolWindowId::from_stored(name);
            self.known.insert(id.as_str(), id);
            tabs.push(id);
        }
        self.group_count = self.group_count.saturating_add(1);
        let selected = tabs.iter().copied().find(|id| Some(id.as_str()) == selected);
        Ok(ToolWindowGroup { id: GroupId(self.group_count), windows: tabs, selected, is_auto_hidden })
    }
}

/// Returns what is kept of `node`, a part of `layout`.
fn stored_node(node: &DockNode, layout: &DockLayout) -> StoredNode {
    match node {
        DockNode::DocumentWell => StoredNode::Documents,
        DockNode::Group(group) => StoredNode::Group(StoredGroup {
            windows: names(&group.windows),
            selected: group.selected.map(|id| id.to_string()),
            is_auto_hidden: group.is_auto_hidden,
            last_docked_here: names(&layout.last_docked_in(group.id)),
        }),
        DockNode::Split(split) => {
            let total: f32 = split.children.iter().map(|child| child.weight).sum();
            let stored_child = |child: &SplitChild| StoredChild { share: share_number(child.weight / total), node: stored_node(&child.node, layout) };
            let axis = match split.axis {
                SplitAxis::Row => StoredAxis::Row,
                SplitAxis::Column => StoredAxis::Column,
            };
            StoredNode::Split { axis, children: split.children.iter().map(stored_child).collect() }
        }
    }
}

/// Returns what is kept of `floating`.
fn stored_floating_group(floating: &FloatingGroup, can_choose_places: bool) -> StoredFloatingGroup {
    StoredFloatingGroup {
        windows: names(&floating.group.windows),
        selected: floating.group.selected.map(|id| id.to_string()),
        place: StoredPlace::new(floating.bounds, floating.monitor.as_ref(), can_choose_places),
        own_window: floating.window_size.map(|size| StoredWindowSize { width: Length::new(size.width), height: Length::new(size.height) }),
    }
}

/// Returns the names of `windows`.
fn names<'window>(windows: impl IntoIterator<Item = &'window ToolWindowId>) -> Vec<String> {
    windows.into_iter().map(ToString::to_string).collect()
}

/// Returns `share` as a weight; one that is too small for that gives zero.
#[expect(clippy::cast_possible_truncation, reason = "a share is at most 1, and a weight need not be more exact than it can be")]
const fn to_weight(share: f64) -> f32 {
    share as f32
}

#[cfg(test)]
#[path = "../tests/unit/stored_tool_windows.rs"]
mod tests;
