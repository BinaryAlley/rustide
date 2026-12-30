//! The [`OverviewView`] type.

use std::f32::consts::TAU;

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder,
    Pixels, Point, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div, point, px, relative,
};
use rustide_commands::CommandArguments;
use rustide_heap_snapshot::{GenerationFill, ObjectNumber};
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, group_digits, to_color, to_pixels};

use crate::{
    command_link::command_link,
    content_findings_view::render_content_findings,
    memory_analysis::MemoryAnalysis,
    numbers::share_of,
    profiler_commands::run_later,
    ring_shape::ring_corners,
    scrolled_page::ScrolledPage,
    shown_overview::{FillPiece, OverviewFigures, RingPart, ShownOverview, WaitingObjects, bar_pieces},
    size_label::{size_label, sizes_label},
    snapshot_commands::{OPEN_OBJECT, OPEN_TYPE},
    table_rows::{RowKey, generation_name},
    type_text::TypeText,
    view_commands::{MISSING_FINDINGS, OPEN_NOT_HELD, OPEN_PINNED_OBJECTS, OPEN_WAITING_FOR_FINALIZER, SHOW_DOMINATORS, SHOW_GENERATIONS},
};

/// What stands in place of what needs the references, while they are not worked out (MEMPROF-034).
pub(crate) const WAITING: &str = "This is shown as soon as the retained sizes of the snapshot are worked out.";

/// The first view of a snapshot: two rings with what is largest, what stands out, and how full the heap is (MEMPROF-065). What it shows belongs to the
/// [`MemoryAnalysis`].
pub(crate) struct OverviewView {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// How far it is scrolled.
    page: ScrolledPage,
    /// The focus handle.
    focus_handle: FocusHandle,
    /// The subscription that draws it again when the analysis changes.
    _observation: Subscription,
}

/// A ring as it is drawn, with its list beside it.
pub(crate) struct DrawnRing {
    /// The heading.
    pub(crate) heading: &'static str,
    /// The id that the names of its parts have.
    pub(crate) ending: &'static str,
    /// Its parts, the largest first.
    pub(crate) rows: Vec<DrawnRingRow>,
    /// How many bytes the whole ring stands for.
    pub(crate) whole: u64,
}

/// A part of a ring as it is drawn.
pub(crate) struct DrawnRingRow {
    /// The name of the row for tests.
    pub(crate) row: String,
    /// How large it is.
    pub(crate) bytes: u64,
    /// What stands before the size, such as the sign for a rough one.
    pub(crate) sign: &'static str,
    /// The name.
    pub(crate) name: Div,
}

/// A ring of the overview with its heading.
struct Ring<'figures> {
    /// The heading.
    heading: &'static str,
    /// The id that the names of its parts have.
    ending: &'static str,
    /// Its parts, the largest first.
    parts: &'figures [RingPart],
    /// How many bytes the whole ring stands for.
    whole: u64,
}

impl OverviewView {
    /// Creates the overview of what `analysis` shows.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        let observation = context.observe(analysis, |_, _, observer_context| observer_context.notify());
        Self { analysis: analysis.clone(), page: ScrolledPage::default(), focus_handle: context.focus_handle(), _observation: observation }
    }
}

/// Returns the corners of the part of a ring in `bounds` from the share `start` of the circle on up to `end`. The ring is `thickness` thick.
fn arc_corners(bounds: Bounds<Pixels>, (start, end): (f32, f32), thickness: Pixels) -> Vec<Point<Pixels>> {
    let (center, outer) = (bounds.center(), bounds.size.width.min(bounds.size.height) / 2.0);
    let corners = ring_corners((f32::from(center.x), f32::from(center.y)), (f32::from(outer - thickness), f32::from(outer)), (start, end));
    corners.into_iter().map(|(x, y)| point(px(x), px(y))).collect()
}

/// Returns the drawing of a ring whose parts have the shares and colors `parts`, the first one at the top.
fn render_circle(parts: Vec<(f32, ThemeColor)>, theme: &Theme) -> impl IntoElement + use<> {
    let metrics = &theme.metrics;
    let (thickness, gap) = (to_pixels(metrics.memory_profiler_ring_thickness), metrics.memory_profiler_ring_gap.get());
    // The gap is as wide on the outer edge of the ring as the theme says.
    let gap_share = gap / (metrics.memory_profiler_ring_size.get() * TAU / 2.0);
    let drawing = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let mut start = 0.0_f32;
            for (share, color) in parts {
                let end = start + share;
                let mut builder = PathBuilder::fill();
                builder.add_polygon(&arc_corners(bounds, (start, (end - gap_share).max(start)), thickness), true);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, to_color(color));
                }
                start = end;
            }
        },
    );
    drawing.absolute().size_full()
}

/// Returns a small square in `color`, which stands beside the name of what has that color.
fn color_mark(color: ThemeColor, theme: &Theme) -> Div {
    div().flex_none().size(to_pixels(theme.metrics.memory_profiler_mark_size)).bg(to_color(color))
}

/// Returns `drawn` as a row of the list beside the ring `ending`: the mark in `color`, the size in its column, and the name in all the room behind.
fn render_ring_row(ending: &'static str, drawn: DrawnRingRow, color: ThemeColor, theme: &Theme) -> Div {
    let metrics = &theme.metrics;
    let DrawnRingRow { row, bytes, sign, name } = drawn;
    let size = sizes_label(format!("memory-profiler-size-{ending}-{row}"), |write| format!("{sign}{}", write(bytes))).flex_none();
    let size = size.w(to_pixels(metrics.memory_profiler_size_column_width)).whitespace_nowrap().text_right();
    let selector = format!("memory-profiler-name-{ending}-{row}");
    let name = name.debug_selector(move || selector).flex_1().min_w_0();
    div().flex().items_center().gap(to_pixels(metrics.list_cell_inset)).child(color_mark(color, theme)).child(size).child(name)
}

/// Returns the row of `part`: its size and its name as a link, before which Largest Retained has the number of its objects.
fn draw_part(ring: &Ring<'_>, part: &RingPart, theme: &Theme, app: &App) -> DrawnRingRow {
    let row = RowKey::Type(part.number.get()).text();
    let ending = format!("{}-{row}", ring.ending);
    // The link of what is retained leads to the group among the dominators.
    let (command, count) = if ring.ending == "types" { (OPEN_TYPE, None) } else { (SHOW_DOMINATORS, Some(part.count_text())) };
    let link = command_link(command, &ending, &part.name.name, CommandArguments::default().with("row", row.clone()), theme, app);
    let name = div().flex().gap(to_pixels(theme.metrics.list_cell_inset)).children(count.map(|text| div().flex_none().child(text))).child(link);
    DrawnRingRow { row, bytes: part.bytes, sign: "", name }
}

/// Returns how wide a ring with its list beside it wants to be at least. Where two of them have no room side by side, they stand below each other.
fn ring_width(theme: &Theme) -> Pixels {
    let metrics = &theme.metrics;
    to_pixels(metrics.memory_profiler_ring_size) + to_pixels(metrics.list_cell_inset) * 2.0 + to_pixels(metrics.memory_profiler_ring_list_width)
}

/// Returns `ring` of the overview.
fn render_ring(ring: &Ring<'_>, theme: &Theme, app: &App) -> AnyElement {
    let rows = ring.parts.iter().map(|part| draw_part(ring, part, theme, app)).collect();
    render_drawn_ring(DrawnRing { heading: ring.heading, ending: ring.ending, rows, whole: ring.whole }, theme)
}

/// Returns `ring` with its heading, the size of the whole in the middle, and its parts beside it (MEMPROF-066).
pub(crate) fn render_drawn_ring(ring: DrawnRing, theme: &Theme) -> AnyElement {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let gap = to_pixels(metrics.list_cell_inset);
    let named = ring.rows.iter().fold(0_u64, |sum, part| sum.saturating_add(part.bytes));
    let rest = ring.whole.saturating_sub(named);
    let mut shares: Vec<(f32, ThemeColor)> =
        ring.rows.iter().zip(colors.memory_profiler_chart).map(|(part, color)| (share_of(part.bytes, ring.whole), color)).collect();
    shares.push((share_of(rest, ring.whole), colors.memory_profiler_chart_rest));
    let ending = ring.ending;
    let rows = ring.rows.into_iter().zip(colors.memory_profiler_chart).map(|(part, color)| render_ring_row(ending, part, color, theme));
    let others = (rest > 0).then(|| {
        let name = div().child(div().truncate().child("Everything else"));
        render_ring_row(ending, DrawnRingRow { row: "rest".to_owned(), bytes: rest, sign: "", name }, colors.memory_profiler_chart_rest, theme)
    });
    let middle = size_label(format!("memory-profiler-size-{}", ring.ending), ring.whole);
    let size = to_pixels(metrics.memory_profiler_ring_size);
    let circle = div().relative().flex_none().size(size).flex().items_center().justify_center().child(render_circle(shares, theme)).child(middle);
    let list = div().flex_grow(1.0).flex_shrink(1.0).flex_basis(to_pixels(metrics.memory_profiler_ring_list_width)).min_w_0().overflow_hidden();
    let list = list.flex().flex_col().children(rows).children(others);
    let selector = format!("memory-profiler-largest-{}", ring.ending);
    div()
        .debug_selector(move || selector)
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .flex_basis(ring_width(theme))
        .min_w_0()
        .flex()
        .flex_col()
        .gap(gap)
        .child(heading(ring.heading))
        .child(div().flex().flex_wrap().items_center().gap(gap + gap).child(circle).child(list))
        .into_any_element()
}

/// Returns `text` as a heading.
pub(crate) fn heading(text: &str) -> Div {
    div().font_weight(FontWeight::BOLD).child(text.to_owned())
}

/// Returns the `text` of the finding called `selector` and its `list` beside each other, or below each other where there is no room for two rings either
/// (MEMPROF-067).
pub(crate) fn finding_parts(selector: &'static str, text: Div, list: Div, theme: &Theme) -> Div {
    let gap = to_pixels(theme.metrics.list_cell_inset);
    let part = |content: Div, name: &'static str| {
        let sized = content.debug_selector(move || format!("{selector}-{name}")).flex_grow(1.0).flex_shrink(1.0).flex_basis(ring_width(theme));
        sized.min_w_0().flex().flex_col()
    };
    div().flex().flex_wrap().gap(gap + gap).child(part(text, "text")).child(part(list, "list"))
}

/// Returns the row of `object` in a finding, which a double-click opens.
fn render_object(overview: &ShownOverview, object: ObjectNumber) -> AnyElement {
    let heap = overview.heap();
    let name = heap.type_of(object).map_or_default(|kind| TypeText::of(heap, kind).name);
    let address = heap.address_of(object).map_or_default(|known| format!("0x{known:X}"));
    let retained = heap.retained_size_of(object).unwrap_or_default();
    let row = RowKey::Object(object.get()).text();
    sizes_label(format!("memory-profiler-waiting-{row}"), |write| format!("{name} at {address}, {} retained", write(retained)))
        .truncate()
        .on_click(move |event, _, click_app| {
            if event.click_count() >= 2 {
                run_later(OPEN_OBJECT, CommandArguments::default().with("row", row.clone()), click_app);
            }
        })
        .into_any_element()
}

/// Returns the finding about the objects that only the queue of finalizers holds (MEMPROF-067).
fn render_waiting(overview: &ShownOverview, waiting: Option<&WaitingObjects>, theme: &Theme, app: &App) -> AnyElement {
    let dim = to_color(theme.colors.text_secondary);
    let gap = to_pixels(theme.metrics.list_cell_inset);
    let page = div().debug_selector(|| "memory-profiler-finalizers".to_owned()).flex().flex_col();
    let Some(found) = waiting else { return page.child(heading("Waiting for a finalizer")).child(div().text_color(dim).child(WAITING)).into_any_element() };
    if found.total.object_count == 0 {
        return page.child(div().text_color(dim).child("Waiting for a finalizer: nothing was found.")).into_any_element();
    }
    let noun = if found.total.object_count == 1 { "object" } else { "objects" };
    let count = format!("{} {noun}", group_digits(&found.total.object_count.to_string()));
    let link = command_link(OPEN_WAITING_FOR_FINALIZER, "found", &count, CommandArguments::default(), theme, app);
    let text = div()
        .child(heading("Waiting for a finalizer"))
        .child("These objects are in memory only because their finalizers have not run yet. Disposing of them in time frees them earlier.")
        .child(div().flex().gap(gap).child(link).child(size_label("memory-profiler-waiting-size", found.total.bytes)));
    let largest = found.largest.iter().map(|object| render_object(overview, *object));
    page.child(finding_parts("memory-profiler-finalizers", text, div().children(largest), theme)).into_any_element()
}

/// Returns the color of a piece of the bar of a part of the heap.
fn piece_color(piece: FillPiece, theme: &Theme) -> ThemeColor {
    let [used, pinned, ..] = theme.colors.memory_profiler_chart;
    match piece {
        FillPiece::Used => used,
        FillPiece::Pinned => pinned,
        FillPiece::Free => theme.colors.memory_profiler_chart_rest,
    }
}

/// Returns the row of a part of the heap: its numbers, and the bar with what is used where (MEMPROF-068).
fn render_fill(fill: &GenerationFill, theme: &Theme) -> Div {
    let pieces = bar_pieces(&fill.slices);
    let whole = pieces.iter().fold(0_u64, |sum, (bytes, _)| sum.saturating_add(*bytes));
    let shown = pieces.iter().map(|(bytes, piece)| div().h_full().w(relative(share_of(*bytes, whole))).bg(to_color(piece_color(*piece, theme))));
    let bar = div().w_full().h(to_pixels(theme.metrics.memory_profiler_fill_height)).flex().overflow_hidden().children(shown);
    let stretches = if fill.stretch_count == 1 { "1 stretch".to_owned() } else { format!("{} stretches", group_digits(&fill.stretch_count.to_string())) };
    let name = generation_name(fill.generation);
    let text = sizes_label(format!("memory-profiler-fill-{name}"), |write| {
        let [total, pinned, used, free] = [fill.total_bytes, fill.pinned.bytes, fill.used.bytes, fill.free_bytes()].map(write);
        format!("{name}: {stretches}, {total} in total, {pinned} pinned, {used} used, {free} free")
    });
    div().flex().flex_col().child(text).child(bar)
}

/// Returns how full the heap of `figures` is (MEMPROF-068).
fn render_heap(figures: &OverviewFigures, theme: &Theme, app: &App) -> AnyElement {
    let gap = to_pixels(theme.metrics.list_cell_inset);
    let title = command_link(SHOW_GENERATIONS, "heading", "How full the heap is", CommandArguments::default(), theme, app).font_weight(FontWeight::BOLD);
    let legend = [(FillPiece::Used, "Used"), (FillPiece::Pinned, "Pinned"), (FillPiece::Free, "Free")]
        .map(|(piece, label)| div().flex().items_center().gap(gap).child(color_mark(piece_color(piece, theme), theme)).child(label));
    let pinned = figures.pinned.map(|total| {
        let text = format!("Pinned Objects ({})", group_digits(&total.object_count.to_string()));
        div().flex().child(command_link(OPEN_PINNED_OBJECTS, "found", &text, CommandArguments::default(), theme, app))
    });
    let not_held = figures.not_held.map(|total| {
        let text = format!("Objects That Nothing Holds ({})", group_digits(&total.object_count.to_string()));
        div().flex().child(command_link(OPEN_NOT_HELD, "found", &text, CommandArguments::default(), theme, app))
    });
    div()
        .debug_selector(|| "memory-profiler-heap".to_owned())
        .flex()
        .flex_col()
        .gap(gap)
        .child(div().flex().child(title))
        .child(div().flex().gap(gap + gap).children(legend))
        .children(figures.shown_fills().map(|fill| render_fill(fill, theme)))
        .children(pinned)
        .children(not_held)
        .into_any_element()
}

/// Returns all parts of `overview` with its `figures` from top to bottom.
fn render_figures(overview: &ShownOverview, figures: &OverviewFigures, theme: &Theme, app: &App) -> Vec<AnyElement> {
    let gap = to_pixels(theme.metrics.list_cell_inset);
    let types = Ring { heading: "Largest Types", ending: "types", parts: &figures.largest_types, whole: figures.total.bytes };
    let retained = figures.largest_retained.as_ref().map_or_else(
        || div().flex_grow(1.0).flex_shrink(1.0).flex_basis(ring_width(theme)).min_w_0().child(heading("Largest Retained")).child(WAITING).into_any_element(),
        |(parts, whole)| render_ring(&Ring { heading: "Largest Retained", ending: "retained", parts, whole: *whole }, theme, app),
    );
    let rings = div().flex().flex_wrap().gap(gap + gap).child(render_ring(&types, theme, app)).child(retained).into_any_element();
    let missing = MISSING_FINDINGS.map(|(command, label)| div().flex().child(command_link(command, "found", label, CommandArguments::default(), theme, app)));
    let missing = div().flex().flex_col().children(missing).into_any_element();
    let mut parts = vec![rings];
    parts.extend(render_content_findings(overview, theme, app));
    parts.extend([render_waiting(overview, figures.waiting.as_ref(), theme, app), missing, render_heap(figures, theme, app)]);
    parts
}

impl Focusable for OverviewView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OverviewView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let gap = to_pixels(theme.metrics.list_cell_inset);
        let app: &App = context;
        let overview = self.analysis.read(app).overview();
        let message = overview.and_then(ShownOverview::message).map(ToOwned::to_owned);
        let parts = overview.and_then(|shown| Some(render_figures(shown, shown.figures()?, &theme, app))).unwrap_or_default();
        let body = div().flex().flex_col().gap(gap + gap).p(gap).children(message).children(parts);
        let page = self.page.render("memory-profiler-overview", body, |this: &mut Self| &mut this.page, &theme, context);
        div().id("memory-profiler-overview-page").track_focus(&self.focus_handle).size_full().child(page)
    }
}
