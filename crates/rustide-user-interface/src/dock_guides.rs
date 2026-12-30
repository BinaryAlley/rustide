//! Where the dock guides are while a tool window is dragged, and the area a drop would fill (DOCK-013 to DOCK-016).

use std::f32::consts::SQRT_2;

use gpui::{Bounds, Pixels, Point, Size, point, px, size};
use rustide_theme::ThemeMetrics;

use crate::{DockSide, DockTarget, GroupId, GroupPosition, SplitAxis, dock_layout::BESIDE_DOCUMENTS_SHARE};

/// One dock target on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DockGuide {
    /// Where dropping on it docks the window.
    pub target: DockTarget,
    /// Where it is drawn, in window coordinates.
    pub bounds: Bounds<Pixels>,
}

/// A single target at an edge of the area that holds the panes (DOCK-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeGuide {
    /// The plate behind the target.
    pub plate: Bounds<Pixels>,
    /// The target.
    pub guide: DockGuide,
}

/// The pane that a cross of dock targets is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DockPane {
    /// The pane of a tab group.
    Group(GroupId),
    /// The document area.
    Documents,
}

/// What is drawn on a dock target: a small window, where the dragged window would go (DOCK-014). All of it is inside the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetGlyph {
    /// The small window.
    pub window: Bounds<Pixels>,
    /// The title strip of the small window.
    pub title_strip: Bounds<Pixels>,
    /// The dotted line that splits the small window, on an inner target.
    pub divider: Option<Bounds<Pixels>>,
    /// The arrow beside the small window, on an outer and an edge target.
    pub arrow: Option<TargetArrow>,
}

/// The arrow on a dock target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetArrow {
    /// Where it is.
    pub bounds: Bounds<Pixels>,
    /// The side it points to.
    pub side: DockSide,
}

/// The cross of dock targets over one pane (DOCK-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockCross {
    /// The bounds of the plate behind the targets, which has the shape of a cross itself, see [`Self::is_on_plate`].
    pub plate: Bounds<Pixels>,
    /// The nine targets.
    pub guides: Vec<DockGuide>,
}

/// Everything that a dragged window can be dropped on at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DockGuides {
    /// The targets at the edges.
    pub(crate) edges: Vec<EdgeGuide>,
    /// The cross, when the pointer is over a pane.
    pub(crate) cross: Option<DockCross>,
}

impl DockGuides {
    /// Returns the guide that a drop at `position` goes to, if any. The cross is on top of the edge targets, with its whole plate (DOCK-058).
    pub(crate) fn at(&self, position: Point<Pixels>, metrics: &ThemeMetrics) -> Option<DockGuide> {
        match &self.cross {
            Some(cross) if cross.is_on_plate(position, metrics) => guide_at(&cross.guides, position),
            Some(_) | None => self.edges.iter().map(|edge| edge.guide).find(|guide| guide.bounds.contains(&position)),
        }
    }
}

impl DockCross {
    /// Returns whether `position` is on the plate: on one of its arms, or in one of the corners between two arms that a diagonal cuts off.
    pub(crate) fn is_on_plate(&self, position: Point<Pixels>, metrics: &ThemeMetrics) -> bool {
        let center = self.plate.center();
        let (across, down) = (f32::from((position.x - center.x).abs()), f32::from((position.y - center.y).abs()));
        let arm = half_arm(metrics);
        let is_on_arm = across.min(down) <= arm && across.max(down) <= f32::from(self.plate.size.width) / 2.0;
        is_on_arm || across + down <= 2.0_f32.mul_add(arm, metrics.dock_plate_corner_cut.get())
    }
}

/// Returns the corners of the cross-shaped plate in `plate`, clockwise, moved inwards by `inset` from its outline.
pub(crate) fn plate_outline(plate: Bounds<Pixels>, metrics: &ThemeMetrics, inset: f32) -> [Point<Pixels>; 16] {
    let end = f32::from(plate.size.width) / 2.0 - inset;
    let arm = half_arm(metrics) - inset;
    // The diagonal moves inwards as far as the other lines do, so where it meets the arms moves less.
    let turn = (SQRT_2 - 1.0).mul_add(-inset, half_arm(metrics) + metrics.dock_plate_corner_cut.get());
    let center = plate.center();
    [
        (-arm, -end),
        (arm, -end),
        (arm, -turn),
        (turn, -arm),
        (end, -arm),
        (end, arm),
        (turn, arm),
        (arm, turn),
        (arm, end),
        (-arm, end),
        (-arm, turn),
        (-turn, arm),
        (-end, arm),
        (-end, -arm),
        (-turn, -arm),
        (-arm, -turn),
    ]
    .map(|(x, y)| point(center.x + px(x), center.y + px(y)))
}

/// What a window looks like once it is a tab: its page, and its tab beside that. The drop preview has this shape over a row of tabs (DOCK-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageWithTab {
    /// The area of the page, without the row of tabs.
    pub page: Bounds<Pixels>,
    /// The area of the tab, which touches the page and does not reach beyond its ends.
    pub tab: Bounds<Pixels>,
    /// The side of the page that the tab is on.
    pub tab_side: DockSide,
}

impl PageWithTab {
    /// Returns the corners of the one outline around the page and the tab, in order, moved inwards by `inset`. Where the tab begins or ends with the page,
    /// there is no corner between the two.
    pub(crate) fn outline(&self, inset: f32) -> Vec<Point<Pixels>> {
        let Self { page, tab, tab_side } = *self;
        let axis = tab_side.axis();
        let inset = px(inset);
        // Along the row of tabs, and across it.
        let (along, across) = match axis {
            SplitAxis::Column => ([page.left(), page.right(), tab.left(), tab.right()], [page.top(), page.bottom(), tab.top(), tab.bottom()]),
            SplitAxis::Row => ([page.top(), page.bottom(), tab.top(), tab.bottom()], [page.left(), page.right(), tab.left(), tab.right()]),
        };
        let [page_start, page_end, tab_start, tab_end] = along;
        let (page_start, page_end, tab_start, tab_end) = (page_start + inset, page_end - inset, tab_start + inset, tab_end - inset);
        let [page_low, page_high, tab_low, tab_high] = across;
        let (far, joint, tip) = if tab_side.comes_first() {
            (page_high - inset, page_low + inset, tab_low + inset)
        } else {
            (page_low + inset, page_high - inset, tab_high - inset)
        };
        let corners = [
            (page_start, far),
            (page_end, far),
            (page_end, joint),
            (tab_end, joint),
            (tab_end, tip),
            (tab_start, tip),
            (tab_start, joint),
            (page_start, joint),
        ];
        let mut outline: Vec<Point<Pixels>> = corners
            .into_iter()
            .map(|(place, height)| match axis {
                SplitAxis::Column => point(place, height),
                SplitAxis::Row => point(height, place),
            })
            .collect();
        outline.dedup();
        outline
    }
}

/// Returns the place among `tabs`, which are in their order, of a tab that is dropped at `position` on their row: before the first one whose middle is right of
/// it, or behind all (DOCK-074).
pub(crate) fn place_among_tabs(tabs: impl IntoIterator<Item = Bounds<Pixels>>, position: Point<Pixels>) -> usize {
    tabs.into_iter().take_while(|tab| tab.center().x <= position.x).count()
}

/// Returns the look of a tool window in `pane` whose tab is `width` wide and has tabs `before` it that are that wide together. The tab stays within the pane.
pub(crate) fn tool_window_with_tab(pane: Bounds<Pixels>, before: Pixels, width: Pixels, metrics: &ThemeMetrics) -> PageWithTab {
    let row = px(metrics.tab_strip_height.get()).min(pane.size.height);
    let width = width.min(pane.size.width);
    let left = pane.left() + before.min(pane.size.width - width);
    PageWithTab {
        page: Bounds::new(pane.origin, size(pane.size.width, pane.size.height - row)),
        tab: Bounds::new(point(left, pane.bottom() - row), size(width, row)),
        tab_side: DockSide::Bottom,
    }
}

/// Returns half the width of an arm of the cross's plate.
fn half_arm(metrics: &ThemeMetrics) -> f32 {
    metrics.dock_target_size.get() / 2.0 + metrics.dock_plate_margin.get()
}

/// Returns the four edge targets of the dock area `area`, each with its plate and centered along its edge (DOCK-015).
pub fn edge_guides(area: Bounds<Pixels>, metrics: &ThemeMetrics) -> Vec<EdgeGuide> {
    let target = metrics.dock_target_size.get();
    let inset = metrics.edge_target_inset.get();
    let margin = metrics.dock_plate_margin.get();
    let center = area.center();
    let left = f32::from(area.left()) + inset;
    let right = f32::from(area.right()) - inset - target;
    let top = f32::from(area.top()) + inset;
    let bottom = f32::from(area.bottom()) - inset - target;
    let middle_x = (f32::from(center.x) - target / 2.0).round();
    let middle_y = (f32::from(center.y) - target / 2.0).round();
    [(DockSide::Left, left, middle_y), (DockSide::Top, middle_x, top), (DockSide::Right, right, middle_y), (DockSide::Bottom, middle_x, bottom)]
        .into_iter()
        .map(|(side, x, y)| EdgeGuide {
            plate: square(x - margin, y - margin, 2.0_f32.mul_add(margin, target)),
            guide: DockGuide { target: DockTarget::MainWindowEdge(side), bounds: square(x, y, target) },
        })
        .collect()
}

/// Returns the cross of targets centered over `pane`, which is at `bounds`: the center, four inner and four outer targets (DOCK-013, DOCK-014).
pub fn cross_guides(pane: DockPane, bounds: Bounds<Pixels>, metrics: &ThemeMetrics) -> DockCross {
    let target = metrics.dock_target_size.get();
    let pitch = target + metrics.dock_target_gap.get();
    let margin = metrics.dock_plate_margin.get();
    let plate_side = 4.0_f32.mul_add(pitch, target) + 2.0 * margin;
    let center = bounds.center();
    // On whole pixels, so that the thin lines of the glyphs are sharp.
    let plate = square((f32::from(center.x) - plate_side / 2.0).round(), (f32::from(center.y) - plate_side / 2.0).round(), plate_side);
    let cell =
        |column: f32, row: f32| square(f32::from(plate.left()) + column.mul_add(pitch, margin), f32::from(plate.top()) + row.mul_add(pitch, margin), target);
    let at = |position: GroupPosition, column: f32, row: f32| DockGuide {
        target: match pane {
            DockPane::Group(group) => DockTarget::Group { group, position },
            DockPane::Documents => DockTarget::Documents(position),
        },
        bounds: cell(column, row),
    };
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

/// Returns the cross of five targets centered over the document area at `bounds` while a document is dragged: the center and the four inner ones (DOCWELL-071).
pub(crate) fn document_cross(bounds: Bounds<Pixels>, metrics: &ThemeMetrics) -> DockCross {
    let DockCross { plate, guides } = cross_guides(DockPane::Documents, bounds, metrics);
    let guides = guides.into_iter().filter(|guide| !matches!(guide.target, DockTarget::Documents(GroupPosition::Outside(_)))).collect();
    // The outer targets leave a ring free that is as wide as one of them with its gap.
    let ring = metrics.dock_target_size.get() + metrics.dock_target_gap.get();
    let side = 2.0_f32.mul_add(-ring, plate.size.width.into());
    DockCross { plate: square(f32::from(plate.left()) + ring, f32::from(plate.top()) + ring, side), guides }
}

/// Returns what is drawn on the target of `guide` (DOCK-014).
pub fn target_glyph(guide: DockGuide, metrics: &ThemeMetrics) -> TargetGlyph {
    let inset = px(metrics.dock_glyph_inset.get());
    let whole = Bounds::new(guide.bounds.origin + point(inset, inset), guide.bounds.size - size(inset * 2.0, inset * 2.0));
    let strip_of = |window: Bounds<Pixels>| Bounds::new(window.origin, size(window.size.width, px(metrics.dock_glyph_title_strip.get())));
    match guide.target {
        DockTarget::Group { position: GroupPosition::Center, .. } | DockTarget::Tab { .. } | DockTarget::Documents(GroupPosition::Center) => {
            TargetGlyph { window: whole, title_strip: strip_of(whole), divider: None, arrow: None }
        }
        DockTarget::Group { position: GroupPosition::Inside(side), .. } | DockTarget::Documents(GroupPosition::Inside(side)) => {
            TargetGlyph { window: whole, title_strip: strip_of(whole), divider: Some(divider(whole, side, metrics)), arrow: None }
        }
        DockTarget::MainWindowEdge(side)
        | DockTarget::Group { position: GroupPosition::Outside(side), .. }
        | DockTarget::Documents(GroupPosition::Outside(side)) => {
            let window = side_part(whole, side, 0.5);
            let (depth, length) = (px(metrics.dock_arrow_depth.get()), px(metrics.dock_arrow_length.get()));
            let arrow_size = if side.axis() == SplitAxis::Row { size(depth, length) } else { size(length, depth) };
            // In the middle of the half that the small window leaves free.
            let center = whole.center() + (whole.center() - window.center());
            let arrow = TargetArrow { bounds: Bounds::new(center - point(arrow_size.width / 2.0, arrow_size.height / 2.0), arrow_size), side };
            TargetGlyph { window, title_strip: strip_of(window), divider: None, arrow: Some(arrow) }
        }
    }
}

/// Returns the line that splits `window`, a small window on a dock target, for the new part on its `side`: in its middle, on the pixel that is nearer to that
/// side, and inside its outline and below its title strip.
fn divider(window: Bounds<Pixels>, side: DockSide, metrics: &ThemeMetrics) -> Bounds<Pixels> {
    let line = metrics.dock_glyph_line.get();
    let strip = metrics.dock_glyph_title_strip.get();
    let (width, height) = (f32::from(window.size.width), f32::from(window.size.height));
    let place = |length: f32| {
        let near = ((length - line) / 2.0).floor();
        if side.comes_first() { near } else { length - line - near }
    };
    let (x, y, line_width, line_height) = match side.axis() {
        SplitAxis::Row => (place(width), strip, line, height - strip - line),
        SplitAxis::Column => (line, place(height), 2.0_f32.mul_add(-line, width), line),
    };
    Bounds::new(window.origin + point(px(x), px(y)), size(px(line_width), px(line_height)))
}

/// Returns the guide under `position`, if any.
pub fn guide_at(guides: &[DockGuide], position: Point<Pixels>) -> Option<DockGuide> {
    guides.iter().copied().find(|guide| guide.bounds.contains(&position))
}

/// Returns the area a window dropped on `target` would take (DOCK-016): `area` is the dock area, `pane` the target
/// group's pane or the document area, `outer` the bounds of the split holding that pane, and `edge_share` the share an edge drop takes.
pub fn drop_preview(target: DockTarget, area: Bounds<Pixels>, pane: Bounds<Pixels>, outer: Bounds<Pixels>, edge_share: f32) -> Bounds<Pixels> {
    match target {
        DockTarget::MainWindowEdge(side) => side_part(area, side, edge_share),
        DockTarget::Documents(GroupPosition::Outside(side)) => side_part(pane, side, BESIDE_DOCUMENTS_SHARE),
        DockTarget::Group { position: GroupPosition::Center, .. } | DockTarget::Tab { .. } | DockTarget::Documents(GroupPosition::Center) => pane,
        DockTarget::Group { position: GroupPosition::Inside(side), .. } | DockTarget::Documents(GroupPosition::Inside(side)) => side_part(pane, side, 0.5),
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
