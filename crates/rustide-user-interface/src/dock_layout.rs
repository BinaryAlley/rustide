//! The [`DockLayout`] type: where every tool window is, as data. Drawing it is the main window's job.

use std::{
    collections::{BTreeMap, BTreeSet},
    mem,
};

use rustide_theme::ThemeMetrics;
use serde_json::{Value, json};

use crate::{
    DefaultPlace, DockNode, DockSide, DockSplit, DockTarget, DockingError, FloatingBounds, FloatingGroup, FloatingWindowSize, GroupId, GroupPlace,
    GroupPosition, MonitorId, SplitAxis, SplitChild, ToolWindowGroup, ToolWindowId,
    dock_node::{FLOATING_ORIGIN, SlidOutSize},
};

/// The least share that a window docked along an edge takes and leaves, and that a splitter within a window leaves on either side.
pub(crate) const MINIMUM_SHARE: f32 = 0.05;

/// The least share of the room of two panes that either of them can be given. How small they are drawn is limited in pixels (DOCK-019).
pub(crate) const LEAST_PANE_SHARE: f32 = 0.001;

/// The share of a pane a window takes when it is docked beside that pane (an inner or outer target).
const BESIDE_SHARE: f32 = 0.5;

/// The share that a pane beside the documents takes from them, below them (BUILDBASE-002) or on any side (DOCK-056).
pub(crate) const BESIDE_DOCUMENTS_SHARE: f32 = 0.3;

/// Where every tool window is: docked in the tree around the document well, auto-hidden, floating, or closed.
///
/// A closed window keeps its place in its group, so showing it again puts it back where it was. A window not in the
/// layout at all has never been shown. One that a stored layout names and that nobody has registered keeps its place, too, but counts as not there
/// (DOCK-050).
#[derive(Debug, Clone, PartialEq)]
pub struct DockLayout {
    /// The docked panes and the document well.
    root: DockNode,
    /// The floating groups.
    floating: Vec<FloatingGroup>,
    /// The closed windows.
    closed: BTreeSet<ToolWindowId>,
    /// The windows of a stored layout that nobody has registered. They take no room, and only the stored layout names them.
    absent: BTreeSet<ToolWindowId>,
    /// For each floating window, the docked group it left, to dock it back into.
    previous_group: BTreeMap<ToolWindowId, GroupId>,
    /// The windows that were docked below the documents by default, with what orders them there.
    below_documents: BTreeMap<ToolWindowId, GroupPlace>,
    /// The windows that are where [`DefaultPlace::TabAfter`] put them, each with the window that it goes after. The user has not moved them yet.
    tabs_after: BTreeMap<ToolWindowId, ToolWindowId>,
    /// The hidden group of the windows that are new and belong below the documents (DOCK-050).
    new_below_documents: Option<GroupId>,
    /// The sizes that windows slide into view with, for those that the user has resized (DOCK-060).
    slid_out_sizes: BTreeMap<ToolWindowId, SlidOutSize>,
    /// The share of the main window a window takes when docked along one of its edges.
    edge_share: f32,
    /// The number the next new group gets.
    next_group: u32,
}

impl DockLayout {
    /// Creates a layout holding only the document well. A window docked along an edge of the main window takes
    /// `edge_share` of the width or height (between 0.05 and 0.95).
    pub fn new(edge_share: f32) -> Self {
        Self {
            root: DockNode::DocumentWell,
            floating: Vec::new(),
            closed: BTreeSet::new(),
            absent: BTreeSet::new(),
            previous_group: BTreeMap::new(),
            below_documents: BTreeMap::new(),
            tabs_after: BTreeMap::new(),
            new_below_documents: None,
            slid_out_sizes: BTreeMap::new(),
            edge_share: edge_share.clamp(MINIMUM_SHARE, 1.0 - MINIMUM_SHARE),
            next_group: 1,
        }
    }

    /// Creates a layout out of the parts of a stored one, in which no window is there yet: each one comes back to its place with [`Self::add_to_restored`].
    /// `last_docked` has the groups that floating windows were docked in last, and `slid_out_sizes` the sizes that windows slide into view with.
    /// [`Self::set_edge_share`] completes it.
    pub(crate) fn restored(
        root: DockNode,
        floating: Vec<FloatingGroup>,
        closed: BTreeSet<ToolWindowId>,
        last_docked: BTreeMap<ToolWindowId, GroupId>,
        slid_out_sizes: BTreeMap<ToolWindowId, SlidOutSize>,
    ) -> Self {
        let mut layout = Self { root, floating, closed, slid_out_sizes, ..Self::new(0.0) };
        layout.absent = layout.all_groups().iter().flat_map(|group| &group.windows).copied().collect();
        layout.next_group = layout.all_groups().iter().map(|group| group.id.0).max().unwrap_or_default().saturating_add(1);
        layout.previous_group = last_docked.into_iter().filter(|(id, _)| layout.is_floating(*id)).collect();
        // An empty pane that no window comes back to is of no use.
        layout.prune_empty_groups(None);
        layout
    }

    /// Returns the docked tree.
    pub const fn root(&self) -> &DockNode {
        &self.root
    }

    /// Makes a window that is docked along an edge of the main window from now on take `edge_share` of the width or height, as in [`Self::new`].
    pub(crate) const fn set_edge_share(&mut self, edge_share: f32) {
        self.edge_share = edge_share.clamp(MINIMUM_SHARE, 1.0 - MINIMUM_SHARE);
    }

    /// Returns the closed windows, also those that nobody has registered.
    pub(crate) const fn closed(&self) -> &BTreeSet<ToolWindowId> {
        &self.closed
    }

    /// Returns the floating windows that Dock puts back into the docked `group`, also those that nobody has registered.
    pub(crate) fn last_docked_in(&self, group: GroupId) -> Vec<ToolWindowId> {
        self.previous_group.iter().filter(|(id, left)| **left == group && self.is_floating(**id)).map(|(id, _)| *id).collect()
    }

    /// Returns the floating groups. Inside the main window, a later one lies in front of an earlier one (DOCK-070).
    pub fn floating(&self) -> &[FloatingGroup] {
        &self.floating
    }

    /// Returns whether `id` is anywhere in the layout, closed or not.
    pub fn contains(&self, id: ToolWindowId) -> bool {
        self.group_of(id).is_some()
    }

    /// Returns whether `id` has a place in the layout but is not there, because only a stored layout has named it so far.
    pub(crate) fn is_absent(&self, id: ToolWindowId) -> bool {
        self.absent.contains(&id)
    }

    /// Returns whether `id` is in the layout and not closed.
    pub fn is_open(&self, id: ToolWindowId) -> bool {
        self.contains(id) && !self.closed.contains(&id)
    }

    /// Returns the group holding `id`, docked or floating.
    pub fn group_of(&self, id: ToolWindowId) -> Option<&ToolWindowGroup> {
        self.all_groups().into_iter().find(|group| group.windows.contains(&id)).filter(|_| !self.absent.contains(&id))
    }

    /// Returns the group numbered `group`, docked or floating.
    pub fn group(&self, group: GroupId) -> Option<&ToolWindowGroup> {
        self.all_groups().into_iter().find(|candidate| candidate.id == group)
    }

    /// Returns whether the group of `id` floats.
    pub fn is_floating(&self, id: ToolWindowId) -> bool {
        self.floating.iter().any(|floating| floating.group.windows.contains(&id))
    }

    /// Returns the open windows of `group`, in tab order.
    pub fn open_windows(&self, group: &ToolWindowGroup) -> Vec<ToolWindowId> {
        group.windows.iter().copied().filter(|id| self.can_be_seen(*id)).collect()
    }

    /// Returns the window `group` shows: its selected window if open, otherwise its first open window.
    pub fn shown_window(&self, group: &ToolWindowGroup) -> Option<ToolWindowId> {
        group.selected.filter(|id| self.can_be_seen(*id)).or_else(|| self.open_windows(group).first().copied())
    }

    /// Returns whether `node` takes space in the docked area: the document well, a split with such a child, or a
    /// group that is not auto-hidden and has an open window.
    pub fn takes_space(&self, node: &DockNode) -> bool {
        match node {
            DockNode::DocumentWell => true,
            DockNode::Group(group) => !group.is_auto_hidden && !self.open_windows(group).is_empty(),
            DockNode::Split(split) => split.children.iter().any(|child| self.takes_space(&child.node)),
        }
    }

    /// Returns the least size of `node` along `axis`, in which each pane in it has the least size and there is room for the splitters between them (DOCK-019).
    pub(crate) fn least_size(&self, node: &DockNode, axis: SplitAxis, metrics: &ThemeMetrics) -> f32 {
        match node {
            DockNode::DocumentWell | DockNode::Group(_) => metrics.smallest_pane_size.get(),
            DockNode::Split(split) => {
                let shown = split.children.iter().filter(|child| self.takes_space(&child.node)).map(|child| self.least_size(&child.node, axis, metrics));
                if split.axis == axis {
                    let splitter = metrics.splitter_width.get();
                    // There is one splitter fewer than panes.
                    (shown.map(|least| least + splitter).sum::<f32>() - splitter).max(0.0)
                } else {
                    shown.fold(0.0, f32::max)
                }
            }
        }
    }

    /// Returns the open windows auto-hidden to each edge of the main window, in order (DOCK-012).
    pub fn auto_hidden(&self) -> BTreeMap<DockSide, Vec<ToolWindowId>> {
        let mut sides: BTreeMap<DockSide, Vec<ToolWindowId>> = BTreeMap::new();
        for group in self.root.groups().into_iter().filter(|group| group.is_auto_hidden) {
            let side = self.auto_hide_side(group.id);
            sides.entry(side).or_default().extend(self.open_windows(group));
        }
        sides.retain(|_, windows| !windows.is_empty());
        sides
    }

    /// Returns the edge of the main window a docked group is hidden to: the side of the document well it is on, in
    /// the innermost split that holds both.
    pub fn auto_hide_side(&self, group: GroupId) -> DockSide {
        let group_path = self.root.find_path(&|node| matches!(node, DockNode::Group(candidate) if candidate.id == group));
        let well_path = self.root.find_path(&|node| matches!(node, DockNode::DocumentWell));
        let (Some(group_path), Some(well_path)) = (group_path, well_path) else { return DockSide::Right };
        let common = group_path.iter().zip(&well_path).take_while(|(first, second)| first == second).count();
        let (Some(group_index), Some(well_index)) = (group_path.get(common), well_path.get(common)) else { return DockSide::Right };
        let axis = match self.root.at(group_path.get(..common).unwrap_or_default()) {
            Some(DockNode::Split(split)) => split.axis,
            Some(DockNode::DocumentWell | DockNode::Group(_)) | None => SplitAxis::Row,
        };
        match (axis, group_index < well_index) {
            (SplitAxis::Row, true) => DockSide::Left,
            (SplitAxis::Row, false) => DockSide::Right,
            (SplitAxis::Column, true) => DockSide::Top,
            (SplitAxis::Column, false) => DockSide::Bottom,
        }
    }

    /// Puts `id` at `default_place`, unless the layout has it already. It is open there, unless it floats. Below the documents the first tab is selected,
    /// whichever window came last. The windows that go after `id` and came before it join it.
    pub fn add(&mut self, id: ToolWindowId, default_place: impl Into<DefaultPlace>) {
        if self.absent.remove(&id) || self.contains(id) {
            return;
        }
        // They leave first, so that the panes are shared out as if they had come later.
        let followers = self.followers(id);
        for (follower, _) in &followers {
            self.detach(*follower);
        }
        match default_place.into() {
            DefaultPlace::Edge(side) => self.insert_at_edge(id, side),
            DefaultPlace::BesideDocuments(side) => self.insert_before_edge(id, side),
            DefaultPlace::BelowDocuments(place) => self.insert_below_documents(id, place),
            DefaultPlace::TabAfter(neighbor) => {
                self.tabs_after.insert(id, neighbor);
                self.insert_tab_after(id, neighbor);
            }
            DefaultPlace::Floating { width, height, .. } => self.insert_floating(id, width, height),
        }
        for (follower, neighbor) in followers {
            self.insert_tab_after(follower, neighbor);
        }
    }

    /// Puts `id` back at its place in a layout that was stored. Nothing that is open gives way to a window that the layout does not know (DOCK-050): it becomes
    /// the tab behind another one when `default_place` says so and that one can be seen, stays closed when it floats there, and is otherwise hidden at the edge
    /// where it would be.
    pub(crate) fn add_to_restored(&mut self, id: ToolWindowId, default_place: DefaultPlace) {
        if let DefaultPlace::BelowDocuments(place) = default_place {
            self.below_documents.insert(id, place);
        }
        if self.absent.remove(&id) || self.contains(id) {
            return;
        }
        match default_place {
            DefaultPlace::Edge(side) | DefaultPlace::BesideDocuments(side) => self.hide_at_edge(id, side),
            DefaultPlace::BelowDocuments(place) => self.hide_below_documents(id, place),
            DefaultPlace::TabAfter(neighbor) => {
                let docked = self.docked_group_of(neighbor).map(|group| group.id);
                match docked {
                    Some(_) if self.is_open(neighbor) => {
                        self.tabs_after.insert(id, neighbor);
                        self.insert_tab_after(id, neighbor);
                    }
                    Some(group) => self.hide_at_edge(id, self.auto_hide_side(group)),
                    None => self.hide_at_edge(id, DockSide::Right),
                }
            }
            DefaultPlace::Floating { width, height, .. } => self.insert_floating(id, width, height),
        }
    }

    /// Opens `id` again where it was, selecting it in its group. A window never shown before is shown at `default_place`.
    pub fn show(&mut self, id: ToolWindowId, default_place: impl Into<DefaultPlace>) {
        self.add(id, default_place);
        self.closed.remove(&id);
        self.select(id);
    }

    /// Opens `id` as [`Self::show`] does, but behind the tab that its group shows, so that whatever can be seen still can (DOCK-064).
    pub(crate) fn show_behind(&mut self, id: ToolWindowId, default_place: DefaultPlace) {
        let in_view: BTreeSet<ToolWindowId> = self.all_groups().into_iter().filter_map(|group| self.shown_window(group)).collect();
        self.show(id, default_place);
        let covered = self.group_of(id).and_then(|group| group.windows.iter().copied().find(|window| *window != id && in_view.contains(window)));
        if let Some(window) = covered {
            self.select(window);
        }
    }

    /// Gives the groups numbers that no group of `before` has, whose place this layout takes. A floating group that is at the same place in both keeps the
    /// number that it has in `before`, so that its window stays (DOCK-064).
    pub(crate) fn renumber_after(&mut self, before: &Self) {
        self.renumber(before, is_at_same_place);
    }

    /// Does what [`Self::renumber_after`] does where floating groups are panels inside the main window, unless the user has made windows of them (DOCK-071). A
    /// window is the same in both layouts when it has the same tool windows, wherever its panel was, and it has the size then that it has in `before`.
    pub(crate) fn renumber_beside_panels(&mut self, before: &Self) {
        for floating in self.floating.iter_mut().filter(|floating| floating.window_size.is_some()) {
            let is_same = |other: &&FloatingGroup| other.window_size.is_some() && other.group.windows == floating.group.windows;
            if let Some(same) = before.floating.iter().find(is_same) {
                floating.window_size = same.window_size;
            }
        }
        self.renumber(before, |one, other| match (one.window_size, other.window_size) {
            (Some(_), Some(_)) => true,
            (None, None) => is_at_same_place(one, other),
            (Some(_), None) | (None, Some(_)) => false,
        });
    }

    /// Gives the groups numbers that no group of `before` has, except for a floating group that has the same tool windows as one there and `is_same` as that
    /// one: it gets the number of that one.
    fn renumber(&mut self, before: &Self, is_same: impl Fn(&FloatingGroup, &FloatingGroup) -> bool) {
        let mut next = self.next_group.max(before.next_group);
        let mut numbers: BTreeMap<GroupId, GroupId> = BTreeMap::new();
        for floating in &self.floating {
            let same = before.floating.iter().find(|other| other.group.windows == floating.group.windows && is_same(floating, other));
            if let Some(other) = same {
                numbers.insert(floating.group.id, other.group.id);
            }
        }
        for group in self.root.groups_mut().into_iter().chain(self.floating.iter_mut().map(|floating| &mut floating.group)) {
            group.id = *numbers.entry(group.id).or_insert_with(|| {
                let number = GroupId(next);
                next = next.saturating_add(1);
                number
            });
        }
        self.next_group = next;
        self.previous_group = mem::take(&mut self.previous_group).into_iter().filter_map(|(id, left)| Some((id, *numbers.get(&left)?))).collect();
        self.new_below_documents = self.new_below_documents.and_then(|group| numbers.get(&group).copied());
    }

    /// Closes `id`. It keeps its place, so [`Self::show`] puts it back there.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when `id` is not in the layout.
    pub fn close(&mut self, id: ToolWindowId) -> Result<(), DockingError> {
        self.require(id)?;
        self.closed.insert(id);
        Ok(())
    }

    /// Selects `id` in its group, so the group shows it.
    pub fn select(&mut self, id: ToolWindowId) {
        if let Some(group) = self.group_of_mut(id) {
            group.selected = Some(id);
        }
    }

    /// Auto-hides the docked group of `id`, or docks it again when it is auto-hidden (the pin, DOCK-002).
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when `id` is not in the layout, and [`DockingError::NotDocked`]
    /// when it floats.
    pub fn toggle_auto_hide(&mut self, id: ToolWindowId) -> Result<(), DockingError> {
        self.require(id)?;
        if self.is_floating(id) {
            return Err(DockingError::NotDocked { id: id.to_string() });
        }
        if let Some(group) = self.group_of_mut(id) {
            group.is_auto_hidden = !group.is_auto_hidden;
        }
        Ok(())
    }

    /// Returns whether the group of `id` is auto-hidden.
    pub fn is_auto_hidden(&self, id: ToolWindowId) -> bool {
        self.group_of(id).is_some_and(|group| group.is_auto_hidden && !self.is_floating(id))
    }

    /// Returns the size that the user has given to `id` for when it is slid into view at the edge that it is at, its width or its height. `None` when nobody
    /// has resized it there, and while it floats: whoever draws it gives it the size that it has at first (DOCK-060).
    pub(crate) fn slid_out_size(&self, id: ToolWindowId) -> Option<f32> {
        self.slid_out_sizes.get(&id)?.along(self.edge_axis(id)?)
    }

    /// Makes `size` what [`Self::slid_out_size`] returns for `id` at the edge that it is at. The other sizes stay as they are, and so does the docked group.
    pub(crate) fn set_slid_out_size(&mut self, id: ToolWindowId, size: f32) {
        let Some(axis) = self.edge_axis(id) else { return };
        let sizes = self.slid_out_sizes.entry(id).or_default();
        match axis {
            SplitAxis::Row => sizes.width = Some(size),
            SplitAxis::Column => sizes.height = Some(size),
        }
    }

    /// Returns the sizes of every window that was resized while it was slid into view, also those that nobody has registered.
    pub(crate) const fn slid_out_sizes(&self) -> &BTreeMap<ToolWindowId, SlidOutSize> {
        &self.slid_out_sizes
    }

    /// Returns the axis along which `id` grows from the edge of the main window that it is at, or `None` while it floats.
    fn edge_axis(&self, id: ToolWindowId) -> Option<SplitAxis> {
        self.group_of(id).filter(|_| !self.is_floating(id)).map(|group| self.auto_hide_side(group.id).axis())
    }

    /// Returns whether `one` and `other` are at the same edge of the main window, docked or auto-hidden. A floating window is at none.
    pub(crate) fn share_edge(&self, one: ToolWindowId, other: ToolWindowId) -> bool {
        let edge = |id| self.group_of(id).filter(|_| !self.is_floating(id)).map(|group| self.auto_hide_side(group.id));
        edge(one).is_some_and(|side| edge(other) == Some(side))
    }

    /// Moves `id` to `target`, opening it if it was closed.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownGroup`] when the target group does not exist, and [`DockingError::TargetNotImplemented`] when docking to the target does
    /// not exist yet. The layout stays as it is then.
    pub fn dock(&mut self, id: ToolWindowId, target: DockTarget) -> Result<(), DockingError> {
        if target.group().and_then(|group| self.group(group)).is_some_and(|found| self.present_windows(found).eq([id])) {
            if target.tab_place().is_some() {
                self.closed.remove(&id);
            }
            return Ok(());
        }
        self.check_target(target)?;
        self.tabs_after.remove(&id);
        if let Some((group, place)) = target.tab_place()
            && self.group_of(id).is_some_and(|own| own.id == group)
        {
            self.move_tab(id, group, place);
            return Ok(());
        }
        self.leave_place(id, target.group());
        if let Some((group, place)) = target.tab_place() {
            self.insert_tab_at(id, group, self.tab_position(group, place));
            return Ok(());
        }
        let new_group = self.new_group(id);
        self.insert_group(new_group, target)
    }

    /// Docks all windows of `group`, which floats or is docked, to `target`, in their order and with the same one in view (DOCK-028, DOCK-055). Closed ones
    /// stay closed. Does nothing when the target is a place in the group itself.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownGroup`] when the group or that of the target does not exist, and [`DockingError::TargetNotImplemented`] when docking to
    /// the target does not exist yet. The layout stays as it is then.
    pub fn dock_group(&mut self, group: GroupId, target: DockTarget) -> Result<(), DockingError> {
        let moved = self.group(group).cloned().ok_or(DockingError::UnknownGroup { group: group.0 })?;
        if target.group() == Some(group) {
            return Ok(());
        }
        self.check_target(target)?;
        let shown = self.shown_window(&moved);
        for id in &moved.windows {
            self.tabs_after.remove(id);
            self.previous_group.remove(id);
            self.detach(*id);
        }
        self.prune_empty_groups(target.group());
        let Some((joined, place)) = target.tab_place() else {
            return self.insert_group(ToolWindowGroup { is_auto_hidden: false, ..moved }, target);
        };
        let shown_before = self.group(joined).and_then(|found| self.shown_window(found));
        let first = self.tab_position(joined, place);
        for (offset, id) in moved.windows.into_iter().enumerate() {
            self.insert_tab_at(id, joined, first.saturating_add(offset));
        }
        // Closed tabs have come, too, and none of them is in view.
        if let Some(in_view) = shown.or(shown_before) {
            self.select(in_view);
        }
        Ok(())
    }

    /// Returns why no window can be docked to `target`, if that is so.
    fn check_target(&self, target: DockTarget) -> Result<(), DockingError> {
        if !target.is_implemented() {
            return Err(DockingError::TargetNotImplemented { target });
        }
        let Some(group) = target.group() else { return Ok(()) };
        let is_there = if target.tab_place().is_some() { self.group(group).is_some() } else { self.group_path(group).is_some() };
        if is_there { Ok(()) } else { Err(DockingError::UnknownGroup { group: group.0 }) }
    }

    /// Floats `id` in its own window at `bounds` (DOCK-009), remembering the docked group it left.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when `id` is not in the layout.
    pub fn float(&mut self, id: ToolWindowId, bounds: FloatingBounds) -> Result<(), DockingError> {
        self.require(id)?;
        let left_group = self.root.groups().into_iter().find(|group| group.windows.contains(&id)).map(|group| group.id);
        let next = self.next_in_view(id);
        match left_group.and_then(|_| self.group_of_mut(id)) {
            Some(docked) => {
                docked.windows.retain(|window| *window != id);
                if docked.selected == Some(id) {
                    docked.selected = None;
                }
            }
            None => self.detach(id),
        }
        if let Some(next) = next {
            self.select(next);
        }
        if let Some(group) = left_group {
            self.previous_group.insert(id, group);
        }
        self.tabs_after.remove(&id);
        self.closed.remove(&id);
        let group = self.new_group(id);
        self.floating.push(FloatingGroup { group, bounds, monitor: None, window_size: None });
        Ok(())
    }

    /// Docks a floating `id` back into the group it left, or at `default_place` when that group is gone. A window that floats there too goes beside the tool
    /// window that the place names (DOCK-023). Does nothing to a docked window.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when `id` is not in the layout.
    pub fn dock_back(&mut self, id: ToolWindowId, default_place: impl Into<DefaultPlace>) -> Result<(), DockingError> {
        self.require(id)?;
        if !self.is_floating(id) {
            return Ok(());
        }
        if let Some(group) = self.previous_group.get(&id).copied().filter(|group| self.group_path(*group).is_some()) {
            return self.dock(id, DockTarget::Group { group, position: GroupPosition::Center });
        }
        self.leave_place(id, None);
        match default_place.into() {
            DefaultPlace::Floating { dock_beside, .. } => {
                self.insert_tab_after(id, dock_beside);
                self.select(id);
            }
            docked @ (DefaultPlace::Edge(_) | DefaultPlace::BesideDocuments(_) | DefaultPlace::BelowDocuments(_) | DefaultPlace::TabAfter(_)) => {
                self.show(id, docked);
            }
        }
        Ok(())
    }

    /// Records that the floating group `group` was moved or resized to `bounds`.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownGroup`] when no floating group has this number.
    pub fn move_floating(&mut self, group: GroupId, bounds: FloatingBounds) -> Result<(), DockingError> {
        self.floating_group_mut(group)?.bounds = bounds;
        Ok(())
    }

    /// Puts the floating group `group` at `bounds` of the main window, where no monitor counts (DOCK-070).
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownGroup`] when no floating group has this number.
    pub(crate) fn place_in_main_window(&mut self, group: GroupId, bounds: FloatingBounds) -> Result<(), DockingError> {
        let floating = self.floating_group_mut(group)?;
        (floating.bounds, floating.monitor) = (bounds, None);
        Ok(())
    }

    /// Makes the floating group `group` the last one, which is the one in front inside the main window (DOCK-070), and returns whether that changed anything.
    pub(crate) fn bring_to_front(&mut self, group: GroupId) -> bool {
        let Some(position) = self.floating.iter().position(|floating| floating.group.id == group) else { return false };
        let is_behind = position.saturating_add(1) < self.floating.len();
        if is_behind {
            let raised = self.floating.remove(position);
            self.floating.push(raised);
        }
        is_behind
    }

    /// Records that the window of the floating group `group` is on `monitor`, whose logical pixels its place counts in (DOCK-043).
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownGroup`] when no floating group has this number.
    pub fn set_monitor(&mut self, group: GroupId, monitor: MonitorId) -> Result<(), DockingError> {
        self.floating_group_mut(group)?.monitor = Some(monitor);
        Ok(())
    }

    /// Records that the floating group `group` is a window of the desktop of `size`, or a panel inside the main window when that is `None` (DOCK-071).
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownGroup`] when no floating group has this number.
    pub(crate) fn set_window_size(&mut self, group: GroupId, size: Option<FloatingWindowSize>) -> Result<(), DockingError> {
        self.floating_group_mut(group)?.window_size = size;
        Ok(())
    }

    /// Moves the splitter after child `index` of the split at `path`, so that child takes `share` of the space it and
    /// the next child that takes space have together. The share is kept between 0.001 and 0.999.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownSplitter`] when there is no such split or no child taking space after `index`.
    pub fn resize(&mut self, path: &[usize], index: usize, share: f32) -> Result<(), DockingError> {
        let unknown = || DockingError::UnknownSplitter { path: path.iter().map(ToString::to_string).collect::<Vec<_>>().join("/"), index };
        let Some(DockNode::Split(split)) = self.root.at(path) else { return Err(unknown()) };
        let next = split
            .children
            .iter()
            .enumerate()
            .skip(index.saturating_add(1))
            .find(|(_, child)| self.takes_space(&child.node))
            .map(|(next, _)| next)
            .ok_or_else(unknown)?;
        let Some(DockNode::Split(resized)) = self.root.at_mut(path) else { return Err(unknown()) };
        let total = match (resized.children.get(index), resized.children.get(next)) {
            (Some(first), Some(second)) => first.weight + second.weight,
            _ => return Err(unknown()),
        };
        let share = share.clamp(LEAST_PANE_SHARE, 1.0 - LEAST_PANE_SHARE);
        if let Some(first) = resized.children.get_mut(index) {
            first.weight = total * share;
        }
        if let Some(second) = resized.children.get_mut(next) {
            second.weight = total * (1.0 - share);
        }
        Ok(())
    }

    /// Returns the layout as automation shows it.
    pub fn to_json(&self) -> Value {
        json!({
            "docked": self.node_json(&self.root),
            "floating": self.floating.iter().filter(|floating| self.present_windows(&floating.group).next().is_some()).map(|floating| json!({
                "group": self.group_json(&floating.group),
                "bounds": { "x": floating.bounds.x, "y": floating.bounds.y, "width": floating.bounds.width, "height": floating.bounds.height },
                "monitor": floating.monitor.as_ref().map(MonitorId::as_str),
            })).collect::<Vec<_>>(),
            "autoHidden": self.auto_hidden().into_iter().map(|(side, windows)| (side.name().to_owned(), json!(windows.iter().map(|id| id.as_str()).collect::<Vec<_>>()))).collect::<serde_json::Map<_, _>>(),
            "closed": self.closed.difference(&self.absent).map(|id| id.as_str()).collect::<Vec<_>>(),
        })
    }

    /// Returns `node` as automation shows it.
    fn node_json(&self, node: &DockNode) -> Value {
        match node {
            DockNode::DocumentWell => {
                let targets = GroupPosition::ALL.map(DockTarget::Documents);
                json!({
                    "kind": "documentWell",
                    "targets": targets.map(|target| json!({ "name": target.to_string(), "isImplemented": target.is_implemented() })),
                })
            }
            DockNode::Group(group) => self.group_json(group),
            DockNode::Split(split) => json!({
                "kind": "split",
                "axis": match split.axis { SplitAxis::Row => "row", SplitAxis::Column => "column" },
                "children": split.children.iter().map(|child| json!({ "weight": child.weight, "node": self.node_json(&child.node) })).collect::<Vec<_>>(),
            }),
        }
    }

    /// Returns `group` as automation shows it.
    fn group_json(&self, group: &ToolWindowGroup) -> Value {
        json!({
            "kind": "group",
            "id": group.id.0,
            "windows": self.present_windows(group).map(ToolWindowId::as_str).collect::<Vec<_>>(),
            "openWindows": self.open_windows(group).iter().map(|id| id.as_str()).collect::<Vec<_>>(),
            "shownWindow": self.shown_window(group).map(ToolWindowId::as_str),
            "isAutoHidden": group.is_auto_hidden,
        })
    }

    /// Returns an error unless `id` is in the layout.
    fn require(&self, id: ToolWindowId) -> Result<(), DockingError> {
        if self.contains(id) { Ok(()) } else { Err(DockingError::UnknownToolWindow { id: id.to_string() }) }
    }

    /// Returns whether `id` is neither closed nor a window that nobody has registered.
    fn can_be_seen(&self, id: ToolWindowId) -> bool {
        !self.closed.contains(&id) && !self.absent.contains(&id)
    }

    /// Returns the windows of `group` that somebody has registered, in tab order.
    fn present_windows(&self, group: &ToolWindowGroup) -> impl Iterator<Item = ToolWindowId> {
        group.windows.iter().copied().filter(|id| !self.absent.contains(id))
    }

    /// Returns the docked group that holds `id`, unless that is hidden or `id` is not there. This is where a window goes that belongs beside `id` (DOCK-046).
    fn docked_group_of(&self, id: ToolWindowId) -> Option<&ToolWindowGroup> {
        self.group_of(id).filter(|group| !group.is_auto_hidden && !self.is_floating(id))
    }

    /// Returns every group, docked first, then floating.
    fn all_groups(&self) -> Vec<&ToolWindowGroup> {
        let mut groups = self.root.groups();
        groups.extend(self.floating.iter().map(|floating| &floating.group));
        groups
    }

    /// Returns the group holding `id`, for changing it.
    fn group_of_mut(&mut self, id: ToolWindowId) -> Option<&mut ToolWindowGroup> {
        if let Some(floating) = self.floating.iter_mut().find(|floating| floating.group.windows.contains(&id)) {
            return Some(&mut floating.group);
        }
        let path = self.root.find_path(&|node| matches!(node, DockNode::Group(group) if group.windows.contains(&id)))?;
        match self.root.at_mut(&path) {
            Some(DockNode::Group(group)) => Some(group),
            Some(DockNode::DocumentWell | DockNode::Split(_)) | None => None,
        }
    }

    /// Returns the floating group `group`, for changing it.
    fn floating_group_mut(&mut self, group: GroupId) -> Result<&mut FloatingGroup, DockingError> {
        self.floating.iter_mut().find(|floating| floating.group.id == group).ok_or(DockingError::UnknownGroup { group: group.0 })
    }

    /// Returns the path of the docked group `group`.
    fn group_path(&self, group: GroupId) -> Option<Vec<usize>> {
        self.root.find_path(&|node| matches!(node, DockNode::Group(candidate) if candidate.id == group))
    }

    /// Returns a new group holding only `id`, selected.
    fn new_group(&mut self, id: ToolWindowId) -> ToolWindowGroup {
        let group = ToolWindowGroup { id: GroupId(self.next_group), windows: vec![id], selected: Some(id), is_auto_hidden: false };
        self.next_group = self.next_group.saturating_add(1);
        group
    }

    /// Puts `new_group` at `target`, which is beside something.
    fn insert_group(&mut self, new_group: ToolWindowGroup, target: DockTarget) -> Result<(), DockingError> {
        match target {
            DockTarget::MainWindowEdge(side) => self.insert_at_root_edge(new_group, side, self.edge_share),
            DockTarget::Documents(GroupPosition::Outside(side)) => self.insert_beside_documents(new_group, side),
            DockTarget::Group { group, position: GroupPosition::Inside(side) } => {
                let path = self.group_path(group).ok_or(DockingError::UnknownGroup { group: group.0 })?;
                self.insert_beside(&path, side, new_group, BESIDE_SHARE);
            }
            DockTarget::Group { group, position: GroupPosition::Outside(side) } => {
                let mut path = self.group_path(group).ok_or(DockingError::UnknownGroup { group: group.0 })?;
                path.pop();
                self.insert_beside(&path, side, new_group, BESIDE_SHARE);
            }
            DockTarget::Documents(GroupPosition::Center | GroupPosition::Inside(_))
            | DockTarget::Group { position: GroupPosition::Center, .. }
            | DockTarget::Tab { .. } => {
                return Err(DockingError::TargetNotImplemented { target });
            }
        }
        Ok(())
    }

    /// Adds `id` as the last tab of `group` and selects it.
    fn insert_as_tab(&mut self, id: ToolWindowId, group: GroupId) {
        self.insert_tab_at(id, group, usize::MAX);
    }

    /// Adds `id` to the windows of `group`, open and closed, at `position`, or as the last one when there are fewer, and selects it.
    fn insert_tab_at(&mut self, id: ToolWindowId, group: GroupId, position: usize) {
        let insert = |target: &mut ToolWindowGroup| {
            target.windows.insert(position.min(target.windows.len()), id);
            target.selected = Some(id);
        };
        let target = self.floating.iter_mut().map(|floating| &mut floating.group).find(|candidate| candidate.id == group);
        if let Some(target) = target {
            insert(target);
            return;
        }
        if let Some(path) = self.group_path(group)
            && let Some(DockNode::Group(docked)) = self.root.at_mut(&path)
        {
            insert(docked);
        }
    }

    /// Gives the tab of `id` another `place` among the open ones of `group`, which it is in, and selects it. A floating window keeps the docked place that it
    /// goes back to (DOCK-077).
    fn move_tab(&mut self, id: ToolWindowId, group: GroupId, place: usize) {
        self.closed.remove(&id);
        if let Some(own) = self.group_of_mut(id) {
            own.windows.retain(|window| *window != id);
        }
        self.insert_tab_at(id, group, self.tab_position(group, place));
    }

    /// Returns where among all windows of `group` a new tab goes that is to have `place` among the open ones: before the one that is there now, or behind all.
    fn tab_position(&self, group: GroupId, place: usize) -> usize {
        self.group(group).map_or(0, |found| {
            let next = self.open_windows(found).get(place).copied();
            next.and_then(|id| found.windows.iter().position(|window| *window == id)).unwrap_or(found.windows.len())
        })
    }

    /// Adds `id` as the last tab of the docked group that holds `neighbor`, which goes on showing what it shows (DOCK-046). When `neighbor` is docked nowhere,
    /// `id` gets a pane of its own at the right, where Solution Explorer is by default.
    fn insert_tab_after(&mut self, id: ToolWindowId, neighbor: ToolWindowId) {
        let Some((docked, shown)) = self.docked_group_of(neighbor).map(|found| (found.id, self.shown_window(found))) else {
            self.insert_at_edge(id, DockSide::Right);
            return;
        };
        self.insert_as_tab(id, docked);
        if let Some(in_front) = shown {
            self.select(in_front);
        }
    }

    /// Returns the windows that go after `id`, and those that go after them, each with the window that it goes after and behind that one.
    fn followers(&self, id: ToolWindowId) -> Vec<(ToolWindowId, ToolWindowId)> {
        let mut found: Vec<(ToolWindowId, ToolWindowId)> = Vec::new();
        let mut next = Some(id);
        let mut position = 0_usize;
        while let Some(neighbor) = next {
            let direct = self.tabs_after.iter().filter(|(_, after)| **after == neighbor).map(|(follower, after)| (*follower, *after));
            // Windows that go after each other must not be found again and again.
            let new: Vec<_> = direct.filter(|pair| !found.contains(pair)).collect();
            found.extend(new);
            next = found.get(position).map(|(follower, _)| *follower);
            position = position.saturating_add(1);
        }
        found
    }

    /// Adds `id` in a floating group of its own with this size, closed.
    fn insert_floating(&mut self, id: ToolWindowId, width: u32, height: u32) {
        let group = self.new_group(id);
        let [width, height] = [width, height].map(|pixels| f32::from(u16::try_from(pixels).unwrap_or(u16::MAX)));
        let bounds = FloatingBounds { x: FLOATING_ORIGIN.0, y: FLOATING_ORIGIN.1, width, height };
        self.floating.push(FloatingGroup { group, bounds, monitor: None, window_size: None });
        self.closed.insert(id);
    }

    /// Docks `id` in a new group along the `side` edge of the main window.
    fn insert_at_edge(&mut self, id: ToolWindowId, side: DockSide) {
        let group = self.new_group(id);
        self.insert_at_root_edge(group, side, self.edge_share);
    }

    /// Docks `id` in a new group between the documents and what is docked along the `side` edge of the main window.
    fn insert_before_edge(&mut self, id: ToolWindowId, side: DockSide) {
        let group = self.new_group(id);
        let share = self.edge_share;
        if let DockNode::Split(split) = &mut self.root
            && split.axis == side.axis()
            && let Some(documents) = split.children.iter().position(|child| child.node.find_path(&|node| matches!(node, DockNode::DocumentWell)).is_some())
        {
            let child = SplitChild { node: DockNode::Group(group), weight: weight_of_share(split, share) };
            split.children.insert(if side.comes_first() { documents } else { documents.saturating_add(1) }, child);
        } else {
            self.insert_at_root_edge(group, side, share);
        }
    }

    /// Docks `id` below the documents: in the group there at the tab that `place` gives it, or in a new pane when there is none.
    fn insert_below_documents(&mut self, id: ToolWindowId, place: GroupPlace) {
        self.below_documents.insert(id, place);
        let is_below = |group: &ToolWindowGroup| group.windows.iter().any(|window| *window != id && self.below_documents.contains_key(window));
        let groups = self.root.groups();
        let candidates = groups.into_iter().filter(|group| is_below(group) && self.auto_hide_side(group.id) == DockSide::Bottom);
        // New windows can be hidden there beside the group that the user sees.
        let Some(existing) = candidates.min_by_key(|group| group.is_auto_hidden).map(|group| group.id) else {
            let group = self.new_group(id);
            self.insert_beside_documents(group, DockSide::Bottom);
            return;
        };
        self.insert_in_order(id, place, existing);
    }

    /// Adds `id` to the docked `group` at the tab that `place` gives it among the windows that belong below the documents, and selects the first tab.
    fn insert_in_order(&mut self, id: ToolWindowId, place: GroupPlace, group: GroupId) {
        let Some(path) = self.group_path(group) else { return };
        if let Some(DockNode::Group(existing)) = self.root.at_mut(&path) {
            let comes_later = |window: &ToolWindowId| self.below_documents.get(window).is_some_and(|other| *other > place);
            let position = existing.windows.iter().position(comes_later).unwrap_or(existing.windows.len());
            existing.windows.insert(position, id);
            existing.selected = existing.windows.first().copied();
        }
    }

    /// Adds `id`, which is new, in a hidden group of its own at the `side` edge of the main window. What can be seen keeps its room.
    fn hide_at_edge(&mut self, id: ToolWindowId, side: DockSide) {
        let group = ToolWindowGroup { is_auto_hidden: true, ..self.new_group(id) };
        self.insert_at_root_edge(group, side, self.edge_share);
    }

    /// Adds `id`, which is new, to the hidden group below the documents that all new windows share which belong there, at the tab that `place` gives it. What
    /// can be seen keeps its room.
    fn hide_below_documents(&mut self, id: ToolWindowId, place: GroupPlace) {
        if let Some(group) = self.new_below_documents.filter(|group| self.group_path(*group).is_some()) {
            self.insert_in_order(id, place, group);
            return;
        }
        let group = ToolWindowGroup { is_auto_hidden: true, ..self.new_group(id) };
        self.new_below_documents = Some(group.id);
        self.insert_beside_documents(group, DockSide::Bottom);
    }

    /// Puts `group` on the `side` of the documents, where it gets a part of their space.
    fn insert_beside_documents(&mut self, group: ToolWindowGroup, side: DockSide) {
        let well_path = self.root.find_path(&|node| matches!(node, DockNode::DocumentWell)).unwrap_or_default();
        self.insert_beside(&well_path, side, group, BESIDE_DOCUMENTS_SHARE);
    }

    /// Puts `group` at the `side` end of the whole docked tree, taking `share` of its space.
    fn insert_at_root_edge(&mut self, group: ToolWindowGroup, side: DockSide, share: f32) {
        let new_node = DockNode::Group(group);
        match &mut self.root {
            DockNode::Split(split) if split.axis == side.axis() => {
                let child = SplitChild { node: new_node, weight: weight_of_share(split, share) };
                if side.comes_first() {
                    split.children.insert(0, child);
                } else {
                    split.children.push(child);
                }
            }
            DockNode::DocumentWell | DockNode::Group(_) | DockNode::Split(_) => {
                let old_root = mem::replace(&mut self.root, DockNode::DocumentWell);
                self.root = Self::split_of(side, new_node, old_root, share);
            }
        }
    }

    /// Puts `group` on the `side` of the node at `path` (not the root), taking `share` of that node's space. A hidden group takes nothing: it gets this share
    /// of the space of both once it is docked.
    fn insert_beside(&mut self, path: &[usize], side: DockSide, group: ToolWindowGroup, share: f32) {
        let Some((index, parent_path)) = path.split_last() else {
            self.insert_at_root_edge(group, side, share);
            return;
        };
        let Some(DockNode::Split(parent)) = self.root.at_mut(parent_path) else { return };
        let is_hidden = group.is_auto_hidden;
        let new_node = DockNode::Group(group);
        if parent.axis == side.axis() {
            let Some(existing) = parent.children.get_mut(*index) else { return };
            let weight = if is_hidden { existing.weight * share / (1.0 - share) } else { existing.weight * share };
            if !is_hidden {
                existing.weight -= weight;
            }
            let position = if side.comes_first() { *index } else { index.saturating_add(1) };
            parent.children.insert(position, SplitChild { node: new_node, weight });
            return;
        }
        let Some(existing) = parent.children.get_mut(*index) else { return };
        let old_node = mem::replace(&mut existing.node, DockNode::DocumentWell);
        existing.node = Self::split_of(side, new_node, old_node, share);
    }

    /// Returns a split putting `new_node` on the `side` of `old_node`, with `share` of the space.
    fn split_of(side: DockSide, new_node: DockNode, old_node: DockNode, share: f32) -> DockNode {
        let new_child = SplitChild { node: new_node, weight: share };
        let old_child = SplitChild { node: old_node, weight: 1.0 - share };
        let children = if side.comes_first() { vec![new_child, old_child] } else { vec![old_child, new_child] };
        DockNode::Split(DockSplit { axis: side.axis(), children })
    }

    /// Takes `id` from where it is so that it can be docked elsewhere, open, and removes the groups that are left empty, except `kept`.
    fn leave_place(&mut self, id: ToolWindowId, kept: Option<GroupId>) {
        let next = self.next_in_view(id);
        self.detach(id);
        if let Some(next) = next {
            self.select(next);
        }
        self.closed.remove(&id);
        self.previous_group.remove(&id);
        self.prune_empty_groups(kept);
    }

    /// Returns the window that its group shows once `id`, which is in view there, has left it: the one whose tab is after its tab, or the one before it when it
    /// is the last (DOCK-063). `None` when it is not in view or is alone.
    fn next_in_view(&self, id: ToolWindowId) -> Option<ToolWindowId> {
        let group = self.group_of(id).filter(|group| self.shown_window(group) == Some(id))?;
        let open = self.open_windows(group);
        let mut after = open.iter().copied().skip_while(|window| *window != id).skip(1);
        after.next().or_else(|| open.iter().copied().take_while(|window| *window != id).last())
    }

    /// Takes `id` out of its group; removes the group when it is left empty, and a split left with one child.
    fn detach(&mut self, id: ToolWindowId) {
        for floating in &mut self.floating {
            floating.group.windows.retain(|window| *window != id);
            if floating.group.selected == Some(id) {
                floating.group.selected = None;
            }
        }
        self.floating.retain(|floating| !floating.group.windows.is_empty());
        Self::detach_from(&mut self.root, id);
    }

    /// Removes the empty groups no floating window will dock back into, except `target`, and tidies the tree.
    fn prune_empty_groups(&mut self, target: Option<GroupId>) {
        let kept: BTreeSet<GroupId> = self.previous_group.values().copied().chain(target).collect();
        Self::prune_from(&mut self.root, &kept);
    }

    /// Removes the empty groups under `node` that are not in `kept`, returning whether `node` itself is now empty.
    fn prune_from(node: &mut DockNode, kept: &BTreeSet<GroupId>) -> bool {
        match node {
            DockNode::DocumentWell => false,
            DockNode::Group(group) => group.windows.is_empty() && !kept.contains(&group.id),
            DockNode::Split(split) => {
                split.children.retain_mut(|child| !Self::prune_from(&mut child.node, kept));
                if split.children.len() == 1
                    && let Some(only) = split.children.pop()
                {
                    *node = only.node;
                    return false;
                }
                split.children.is_empty()
            }
        }
    }

    /// Takes `id` out of the groups under `node` and tidies the tree, returning whether `node` itself is now empty.
    fn detach_from(node: &mut DockNode, id: ToolWindowId) -> bool {
        match node {
            DockNode::DocumentWell => false,
            DockNode::Group(group) => {
                let count = group.windows.len();
                group.windows.retain(|window| *window != id);
                if group.selected == Some(id) {
                    group.selected = None;
                }
                group.windows.len() < count && group.windows.is_empty()
            }
            DockNode::Split(split) => {
                split.children.retain_mut(|child| !Self::detach_from(&mut child.node, id));
                if split.children.len() == 1
                    && let Some(only) = split.children.pop()
                {
                    *node = only.node;
                    return false;
                }
                split.children.is_empty()
            }
        }
    }
}

/// Returns whether two floating groups are at the same place of the same monitor.
fn is_at_same_place(one: &FloatingGroup, other: &FloatingGroup) -> bool {
    one.bounds == other.bounds && one.monitor == other.monitor
}

/// Returns the weight with which a new child of `split` gets `share` of its space.
fn weight_of_share(split: &DockSplit, share: f32) -> f32 {
    let total: f32 = split.children.iter().map(|child| child.weight).sum();
    total * share / (1.0 - share)
}

#[cfg(test)]
#[path = "../tests/unit/dock_layout.rs"]
mod tests;
