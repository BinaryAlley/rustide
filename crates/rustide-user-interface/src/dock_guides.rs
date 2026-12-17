//! Where the dock guides are while a tool window is dragged, and the area a drop would fill (DOCK-013 to DOCK-016).

use gpui::{Bounds, Pixels, Point, Size, point, px, size};
use rustide_theme::ThemeMetrics;

use crate::{DockSide, DockTarget, GroupId, GroupPosition};

/// One dock target on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DockGuide {
    /// Where dropping on it docks the window.
    pub target: DockTarget,
    /// Where it is drawn, in window coordinates.
    pub bounds: Bounds<Pixels>,
}

/// The cross of dock targets over one pane (DOCK-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockCross {
    /// The plate behind the targets.
    pub plate: Bounds<Pixels>,
    /// The nine targets.
    pub guides: Vec<DockGuide>,
}

/// Returns the four edge targets of the dock area `area`, each centered along its edge (DOCK-015).
pub fn edge_guides(area: Bounds<Pixels>, metrics: &ThemeMetrics) -> Vec<DockGuide> {
    let target = metrics.dock_target_size.get();
    let inset = metrics.edge_target_inset.get();
    let center = area.center();
    let left = f32::from(area.left()) + inset;
    let right = f32::from(area.right()) - inset - target;
    let top = f32::from(area.top()) + inset;
    let bottom = f32::from(area.bottom()) - inset - target;
    let middle_x = f32::from(center.x) - target / 2.0;
    let middle_y = f32::from(center.y) - target / 2.0;
    [(DockSide::Left, left, middle_y), (DockSide::Top, middle_x, top), (DockSide::Right, right, middle_y), (DockSide::Bottom, middle_x, bottom)]
        .into_iter()
        .map(|(side, x, y)| DockGuide { target: DockTarget::MainWindowEdge(side), bounds: square(x, y, target) })
        .collect()
}

/// Returns the cross of targets centered over the pane of `group` at `pane`: the center, four inner and four outer
/// targets (DOCK-013, DOCK-014).
pub fn cross_guides(group: GroupId, pane: Bounds<Pixels>, metrics: &ThemeMetrics) -> DockCross {
    let target = metrics.dock_target_size.get();
    let pitch = target + metrics.dock_target_gap.get();
    let margin = metrics.dock_plate_margin.get();
    let plate_side = 4.0_f32.mul_add(pitch, target) + 2.0 * margin;
    let center = pane.center();
    let plate = square(f32::from(center.x) - plate_side / 2.0, f32::from(center.y) - plate_side / 2.0, plate_side);
    let cell =
        |column: f32, row: f32| square(f32::from(plate.left()) + column.mul_add(pitch, margin), f32::from(plate.top()) + row.mul_add(pitch, margin), target);
    let at = |position: GroupPosition, column: f32, row: f32| DockGuide { target: DockTarget::Group { group, position }, bounds: cell(column, row) };
    let guides = vec![
        at(GroupPosition::Center, 2.0, 2.0),
        at(GroupPosition::Inside(DockSide::Left), 1.0, 2.0),
        at(GroupPosition::Inside(DockSide::Top), 2.0, 1.0),
        at(GroupPosition::Inside(DockSide::Right), 3.0, 2.0),
        at(GroupPosition::Inside(DockSide::Bottom), 2.0, 3.0),
        at(GroupPosition::Outside(DockSide::Left), 0.0, 2.0),
        at(GroupPosition::Outside(DockSide::Top), 2.0, 0.0),
        at(GroupPosition::Outside(DockSide::Right), 4.0, 2.0),
        at(GroupPosition::Outside(DockSide::Bottom), 2.0, 4.0),
    ];
    DockCross { plate, guides }
}

/// Returns the guide under `position`, if any.
pub fn guide_at(guides: &[DockGuide], position: Point<Pixels>) -> Option<DockGuide> {
    guides.iter().copied().find(|guide| guide.bounds.contains(&position))
}

/// Returns the area a window dropped on `target` would take (DOCK-016): `area` is the dock area, `pane` the target
/// group's pane, `outer` the bounds of the split holding that pane, and `edge_share` the share an edge drop takes.
pub fn drop_preview(target: DockTarget, area: Bounds<Pixels>, pane: Bounds<Pixels>, outer: Bounds<Pixels>, edge_share: f32) -> Bounds<Pixels> {
    match target {
        DockTarget::MainWindowEdge(side) => side_part(area, side, edge_share),
        DockTarget::Group { position: GroupPosition::Center, .. } => pane,
        DockTarget::Group { position: GroupPosition::Inside(side), .. } => side_part(pane, side, 0.5),
        DockTarget::Group { position: GroupPosition::Outside(side), .. } => side_part(outer, side, 0.5),
    }
}

/// Returns the `share` of `bounds` along its `side`.
fn side_part(bounds: Bounds<Pixels>, side: DockSide, share: f32) -> Bounds<Pixels> {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let (x, y, part_width, part_height) = match side {
        DockSide::Left => (0.0, 0.0, width * share, height),
        DockSide::Right => (width * (1.0 - share), 0.0, width * share, height),
        DockSide::Top => (0.0, 0.0, width, height * share),
        DockSide::Bottom => (0.0, height * (1.0 - share), width, height * share),
    };
    Bounds::new(point(bounds.left() + px(x), bounds.top() + px(y)), size(px(part_width), px(part_height)))
}

/// Returns a square of side `side` whose top left corner is at `x`, `y`.
fn square(x: f32, y: f32, side: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), Size::new(px(side), px(side)))
}

#[cfg(test)]
#[path = "../tests/unit/dock_guides.rs"]
mod tests;
