//! The [`ToolWindowTabDrag`] type: the tab of a tool window dragged along the row of tabs that it is in (DOCK-077).

use gpui::{App, Bounds, Entity, Pixels, Point};
use rustide_commands::CommandArguments;

use crate::{
    CommandDispatcher, DOCK_TOOL_WINDOW, DockTarget, DockingService, GroupId, SHOW_TOOL_WINDOW, ToolWindowId,
    shown_drag::ShownDrag,
    tab_drag::{OtherTab, ShownTabs, TabDrag},
    tool_window_frame::run_for,
};

/// A press on the tab of a tool window, which becomes a drag along the row of tabs as that of a document does ([`TabDrag`]). The layout has the new order once
/// the tab is let go; until then only whoever draws the row shows it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ToolWindowTabDrag {
    /// The group of the tool window.
    group: GroupId,
    /// The open windows of the group in the order of their tabs when the press began.
    tabs: Vec<ToolWindowId>,
    /// The arrangement that the press was in, as the number of switches up to it.
    switch_count: usize,
    /// The place of the tab.
    drag: TabDrag<ToolWindowId>,
    /// Whether the pointer has pulled the tab away from the row and has not come back onto it.
    is_away: bool,
}

impl ToolWindowTabDrag {
    /// Starts watching a press at `start` on the tab of `id`. Returns `None` when that is not open in a group of `service`.
    pub(crate) fn new(id: ToolWindowId, start: Point<Pixels>, service: &DockingService) -> Option<Self> {
        let layout = service.layout();
        let group = layout.group_of(id)?;
        let tabs = layout.open_windows(group);
        let original_index = tabs.iter().position(|tab| *tab == id)?;
        let drag = TabDrag::new(id, start, original_index, 0..=tabs.len().saturating_sub(1));
        Some(Self { group: group.id, tabs, switch_count: service.switch_count(), drag, is_away: false })
    }

    /// Returns the tool window whose tab is dragged.
    pub(crate) const fn id(&self) -> ToolWindowId {
        *self.drag.item()
    }

    /// Returns the group of the tab.
    pub(crate) const fn group(&self) -> GroupId {
        self.group
    }

    /// Returns where the press was.
    pub(crate) const fn start(&self) -> Point<Pixels> {
        self.drag.start()
    }

    /// Returns the drag for drawing the tabs of `group`, if the tab is one of them.
    pub(crate) fn within(&self, group: GroupId) -> Option<TabDrag<ToolWindowId>> {
        (self.group == group).then(|| self.drag.clone())
    }

    /// Returns whether the drag has nothing to go on with, because the row of `service` has other tabs than when it began, or none.
    pub(crate) fn is_over(&self, service: &DockingService) -> bool {
        let layout = service.layout();
        let has_same_tabs = layout.group(self.group).is_some_and(|group| !group.is_auto_hidden && layout.open_windows(group) == self.tabs);
        !has_same_tabs || service.switch_count() != self.switch_count
    }

    /// Returns whether the pointer at `position` moves the tab along the row of tabs at `row`: up to `pull_distance` from it, and only on it once the tab was
    /// pulled farther away.
    pub(crate) fn is_along(&self, row: Bounds<Pixels>, position: Point<Pixels>, pull_distance: f32) -> bool {
        distance_from_row(row, position) <= if self.is_away { 0.0 } else { pull_distance }
    }

    /// Follows the pointer to `position` along the row whose tabs are `drawn`, in the order that they show in. Returns whether the row is to be drawn anew,
    /// and forgets where its tabs were then: until the next frame, nothing is where the last one drew it.
    pub(crate) fn follow(&mut self, position: Point<Pixels>, drawn: &mut Vec<(ToolWindowId, Bounds<Pixels>)>) -> bool {
        self.is_away = false;
        let before = self.drag.target();
        self.drag.follow_along(position, &shown_tabs(self.id(), drawn));
        self.redraw_since(before, drawn)
    }

    /// Puts the tab back at the place that it had, because the pointer has pulled it away from the row whose tabs are `drawn`. Returns what [`Self::follow`]
    /// returns.
    pub(crate) fn pull_away(&mut self, drawn: &mut Vec<(ToolWindowId, Bounds<Pixels>)>) -> bool {
        self.is_away = true;
        let before = self.drag.target();
        self.drag.put_back();
        self.redraw_since(before, drawn)
    }

    /// Brings the window of the tab into view in its group once the press has become a drag.
    pub(crate) fn bring_into_view(&self, docking: &Entity<DockingService>, app: &mut App) {
        let layout = docking.read(app).layout();
        let is_in_view = layout.group(self.group).and_then(|group| layout.shown_window(group)) == Some(self.id());
        if self.drag.target().is_some() && !is_in_view {
            run_for(SHOW_TOOL_WINDOW, self.id(), app);
        }
    }

    /// Returns what a person sees of the drag, once the press has become one and while the tab is moved along the row.
    pub(crate) fn shown(&self) -> Option<ShownDrag> {
        self.drag.target().map(|place| ShownDrag { windows: vec![self.id()], target: Some(DockTarget::Tab { group: self.group, place }), preview: None })
    }

    /// Lets the tab go: the layout gets the order that shows, if it is another one than before.
    pub(crate) fn land(&self, app: &mut App) {
        let Some(place) = self.drag.landing() else { return };
        let target = DockTarget::Tab { group: self.group, place };
        let arguments = CommandArguments::default().with("toolWindow", self.id().as_str()).with("target", target.to_string());
        let outcome = CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, app);
        tracing::debug!(?outcome, "tab of a tool window dropped");
    }

    /// Returns whether the tab stands elsewhere than at `before`, and empties `drawn` then.
    fn redraw_since(&self, before: Option<usize>, drawn: &mut Vec<(ToolWindowId, Bounds<Pixels>)>) -> bool {
        let is_changed = self.drag.target() != before;
        if is_changed {
            drawn.clear();
        }
        is_changed
    }
}

/// Returns how far `position` is from the row of tabs at `row`, across or along it, or 0 on the row.
pub(crate) fn distance_from_row(row: Bounds<Pixels>, position: Point<Pixels>) -> f32 {
    let beside = (row.left() - position.x).max(position.x - row.right());
    let across = (row.top() - position.y).max(position.y - row.bottom());
    f32::from(beside.max(across)).max(0.0)
}

/// Returns the tabs that are `drawn` as they show while that of `dragged` is dragged. The others keep their order among themselves during the drag.
fn shown_tabs(dragged: ToolWindowId, drawn: &[(ToolWindowId, Bounds<Pixels>)]) -> ShownTabs {
    let others = drawn.iter().filter(|(id, _)| *id != dragged).enumerate();
    ShownTabs {
        dragged: drawn.iter().find(|(id, _)| *id == dragged).map(|(_, bounds)| *bounds),
        others: others.map(|(index, (_, bounds))| OtherTab { index, bounds: *bounds }).collect(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/tool_window_tab_drag.rs"]
mod tests;
