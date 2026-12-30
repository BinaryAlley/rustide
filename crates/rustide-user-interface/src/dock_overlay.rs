//! Drawing the dock guides and the drop preview while a tool window is dragged (DOCK-013 to DOCK-016).

use gpui::{
    AnyElement, BorderStyle, Bounds, Canvas, Div, Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _, PathBuilder, Pixels, Point, Styled as _,
    Window, canvas, div, fill, outline, point, px,
};
use rustide_theme::{Theme, ThemeColor, ThemeMetrics};

use crate::{
    DockGuide, DockSide, PageWithTab, SplitAxis, TargetArrow,
    dock_guides::{DockGuides, plate_outline, target_glyph},
    dotted_line::dots,
    to_color,
    triangle::paint_polygon,
};

/// The colors of a dock target.
#[derive(Debug, Clone, Copy)]
struct TargetColors {
    /// Its fill.
    fill: ThemeColor,
    /// Its border.
    border: ThemeColor,
}

/// What a dragged window would take, as it is shown before it is let go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum DropPreview {
    /// The area of a dock target (DOCK-016).
    Area(Bounds<Pixels>),
    /// A page and its tab among those of a pane (DOCK-074).
    PageWithTab(PageWithTab),
}

/// What is shown of the guides at one moment of a drag.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShownGuides {
    /// The guides.
    pub(crate) guides: DockGuides,
    /// What the dragged window would take, when the pointer is on a target that is implemented (DOCK-016, DOCK-056, DOCK-074).
    pub(crate) preview: Option<DropPreview>,
    /// The top left corner of the area that holds the panes, in the coordinates of the guides.
    pub(crate) origin: Point<Pixels>,
}

/// Returns `shown` for an element that fills the area that holds the panes. The cross is on top of the edge targets (DOCK-058).
pub(crate) fn render_dock_overlay(shown: &ShownGuides, theme: &Theme) -> AnyElement {
    let ShownGuides { guides, preview, origin } = shown;
    let origin = *origin;
    let colors = &theme.colors;
    let mut overlay = div().absolute().top(px(0.0)).left(px(0.0)).size_full();
    if let Some(DropPreview::Area(bounds)) = preview {
        overlay = overlay.child(
            placed(*bounds, origin, "drop-preview".to_owned())
                .bg(to_color(colors.drop_preview_fill))
                .border(px(theme.metrics.drop_preview_border.get()))
                .border_color(to_color(colors.drop_preview_border)),
        );
    }
    let at_edge = TargetColors { fill: colors.edge_target_fill, border: colors.edge_target_border };
    for (edge, side) in guides.edges.iter().zip(DockSide::ALL) {
        let plate = placed(edge.plate, origin, format!("dock-edge-plate-{}", side.name()))
            .bg(to_color(colors.edge_plate_fill))
            .border_1()
            .border_color(to_color(colors.edge_plate_border));
        overlay = overlay.child(plate).child(render_target(edge.guide, at_edge, origin, theme));
    }
    if let Some(cross) = &guides.cross {
        let in_cross = TargetColors { fill: colors.dock_target_fill, border: colors.dock_target_border };
        overlay = overlay
            .child(placed(cross.plate, origin, "dock-cross-plate".to_owned()).child(cross_plate(theme)))
            .children(cross.guides.iter().map(|guide| render_target(*guide, in_cross, origin, theme)));
    }
    // The targets can be seen through it (DOCK-074).
    if let Some(DropPreview::PageWithTab(shape)) = preview {
        overlay = overlay.child(render_page_with_tab(*shape, origin, theme));
    }
    overlay.into_any_element()
}

/// Returns the drop preview in the shape of a page with its tab: one see-through area with one border inside its outline, and no line between the two
/// (DOCK-074). The element fills a parent whose top left corner is at `origin`, in the coordinates of `shape`. It is the same for tool windows, whose tabs are
/// below the page, and for documents, whose tabs are above it. Tests find the page as `drop-preview` and the tab as `drop-preview-tab`.
pub fn render_page_with_tab(shape: PageWithTab, origin: Point<Pixels>, theme: &Theme) -> AnyElement {
    let border = theme.metrics.drop_preview_border.get();
    let (fill_color, border_color) = (to_color(theme.colors.drop_preview_fill), to_color(theme.colors.drop_preview_border));
    let painted = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let corners = |inset: f32| -> Vec<Point<Pixels>> { shape.outline(inset).into_iter().map(|corner| corner - origin + bounds.origin).collect() };
            paint_polygon(PathBuilder::fill(), &corners(0.0), fill_color, window);
            // The middle of the line is half its width inside, so that the border does not reach beyond the outline.
            paint_polygon(PathBuilder::stroke(px(border)), &corners(border / 2.0), border_color, window);
        },
    );
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(painted.absolute().size_full())
        .child(placed(shape.page, origin, "drop-preview".to_owned()))
        .child(placed(shape.tab, origin, "drop-preview-tab".to_owned()))
        .into_any_element()
}

/// Returns the target of `guide` with its glyph, which is red when docking there is not implemented (DOCK-056).
fn render_target(guide: DockGuide, colors: TargetColors, origin: Point<Pixels>, theme: &Theme) -> Div {
    let surface = div()
        .absolute()
        .size_full()
        .rounded(px(theme.metrics.dock_target_corner_radius.get()))
        .bg(to_color(colors.fill))
        .border_1()
        .border_color(to_color(colors.border));
    let color = to_color(if guide.target.is_implemented() { theme.colors.dock_target_glyph } else { theme.colors.not_implemented_text });
    let metrics = theme.metrics.clone();
    let glyph = canvas(|_, _, _| (), move |bounds, (), window, _| paint_glyph(DockGuide { bounds, ..guide }, &metrics, color, window)).absolute().size_full();
    placed(guide.bounds, origin, format!("dock-target-{}", guide.target)).child(surface).child(glyph)
}

/// Paints what is on the target of `guide` (DOCK-014).
fn paint_glyph(guide: DockGuide, metrics: &ThemeMetrics, color: Hsla, window: &mut Window) {
    let glyph = target_glyph(guide, metrics);
    window.paint_quad(outline(glyph.window, color, BorderStyle::Solid));
    window.paint_quad(fill(glyph.title_strip, color));
    if let Some(line) = glyph.divider {
        for dot in dots(line) {
            window.paint_quad(fill(dot, color));
        }
    }
    if let Some(arrow) = glyph.arrow {
        paint_polygon(PathBuilder::fill(), &arrow_corners(arrow), color, window);
    }
}

/// Returns the corners of `arrow`: its tip on the side that it points to, and the other two at its opposite side.
fn arrow_corners(arrow: TargetArrow) -> [Point<Pixels>; 3] {
    let bounds = arrow.bounds;
    let center = bounds.center();
    let (near, far) = if arrow.side.comes_first() { (bounds.origin, bounds.bottom_right()) } else { (bounds.bottom_right(), bounds.origin) };
    match arrow.side.axis() {
        SplitAxis::Row => [point(near.x, center.y), point(far.x, near.y), far],
        SplitAxis::Column => [point(center.x, near.y), point(near.x, far.y), far],
    }
}

/// Returns the plate of the cross, which has the shape of a cross too.
fn cross_plate(theme: &Theme) -> Canvas<()> {
    let metrics = theme.metrics.clone();
    let (plate_fill, border) = (to_color(theme.colors.dock_plate_fill), to_color(theme.colors.dock_plate_border));
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let line = metrics.dock_glyph_line.get();
            paint_polygon(PathBuilder::fill(), &plate_outline(bounds, &metrics, 0.0), plate_fill, window);
            // The middle of the border's line is half its width inside, so that the line covers whole pixels.
            paint_polygon(PathBuilder::stroke(px(line)), &plate_outline(bounds, &metrics, line / 2.0), border, window);
        },
    )
    .absolute()
    .size_full()
}

/// Returns a div at `bounds` for a parent whose top left corner is at `origin`, which tests find by `selector`.
fn placed(bounds: Bounds<Pixels>, origin: Point<Pixels>, selector: String) -> Div {
    let place = bounds.origin - origin;
    div().debug_selector(move || selector).absolute().left(place.x).top(place.y).w(bounds.size.width).h(bounds.size.height)
}
