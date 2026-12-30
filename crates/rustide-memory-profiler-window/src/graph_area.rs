//! The [`GraphArea`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _,
    Pixels, Point, Render, ScrollEvent, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, SessionTime, TimeLinePainter, TimeSpan, TimeView, minutes_text, nearest_whole, paint_labels, pointer_capture, to_color, to_pixels,
};
use rustide_workspace::{MemorySnapshotId, RecordedShare};

use crate::{
    allocation_commands::{SELECT_STRETCH, SHOW_ALLOCATIONS},
    command_link::command_link,
    graph_commands::{POINT_IN_GRAPH, SHOW_STRETCH, ZOOM_IN_GRAPH, ZOOM_OUT_GRAPH},
    graph_painter::GraphPainter,
    graph_press::{GraphPress, centered_at},
    memory_analysis::MemoryAnalysis,
    memory_area::MemoryArea,
    memory_graph::MemoryGraph,
    numbers::{megabytes_text, size_text},
    profiler_commands::run_later,
    session_graph::graph_time,
    shown_allocations::{NOTHING_RECORDED, ShownAllocations},
    snapshot_color::snapshot_color,
    snapshot_commands::{OPEN_SNAPSHOT, SELECT_SNAPSHOT},
};

/// The label at the present while the program runs (MEMPROF-021).
const NOW: &str = "Now";

/// How far the pointer has to be dragged over the graph to select a stretch, in pixels. Less than that is a click.
const LEAST_DRAG: f64 = 3.0;

/// One of the drawings on top of each other, all of which have the same width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drawing {
    /// The areas.
    Graph,
    /// The marks of the collections.
    Collections,
    /// The ruler.
    Ruler,
    /// The strip with the whole time.
    Strip,
}

/// The memory over the time with its legend, its ruler and the strip with the whole time (MEMPROF-018, MEMPROF-021 to MEMPROF-025). What it shows belongs to
/// the [`MemoryAnalysis`], and whatever the mouse does here runs a command.
pub(crate) struct GraphArea {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// Where the graph was drawn last.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// What the pressed button has taken hold of.
    press: Option<GraphPress>,
    /// The stretch that is being selected, until the button is released (MEMPROF-090).
    dragged: Option<TimeSpan>,
    /// The subscription that draws it again when the analysis changes.
    _observation: Subscription,
}

impl GraphArea {
    /// Creates the graph of the session of `analysis`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        let observation = context.observe(analysis, |_, _, observer_context| observer_context.notify());
        Self { analysis: analysis.clone(), bounds: Rc::default(), press: None, dragged: None, _observation: observation }
    }

    /// Returns how many pixels `position` is right of the left edge of the graph.
    fn x_of(&self, position: Point<Pixels>) -> f64 {
        self.bounds.get().map_or(0.0, |bounds| f64::from(position.x - bounds.left()))
    }

    /// Takes hold of the graph, or in the strip of its frame. A press beside the frame brings that time into the middle. In the graph a stretch is selected
    /// once allocations were recorded, unless Shift is held (MEMPROF-090).
    fn press(&mut self, is_strip: bool, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        let x = self.x_of(event.position);
        let handle = f64::from(ActiveTheme::of(context).metrics.memory_profiler_strip_handle.get());
        let analysis = self.analysis.read(context);
        let Ok(graph) = analysis.graph() else { return };
        let selects = analysis.has_recorded_allocations() && !event.modifiers.shift;
        let time = graph.view().time_at(x);
        self.press = match (is_strip, selects) {
            (true, _) => GraphPress::in_strip(graph, x, handle),
            (false, true) => Some(GraphPress::Stretch(time.earlier_of(graph.now()))),
            (false, false) => Some(GraphPress::Graph(time)),
        };
        let centered = self.press.is_none().then(|| centered_at(graph, x));
        if let Some(stretch) = centered {
            run_later(SHOW_STRETCH, stretch_arguments(stretch), context);
        }
        context.notify();
    }

    /// Shows less or more of the time around that below the pointer, where a line of text is `line_height` high.
    fn turn_wheel(&self, event: &ScrollEvent, line_height: Pixels, context: &mut Context<'_, Self>) {
        let turned = event.delta.pixel_delta(line_height).y;
        let Ok(graph) = self.analysis.read(context).graph() else { return };
        if turned != px(0.0) {
            let command = if turned > px(0.0) { ZOOM_IN_GRAPH } else { ZOOM_OUT_GRAPH };
            run_later(command, time_arguments(graph.view().time_at(self.x_of(event.position))), context);
            context.stop_propagation();
        }
    }

    /// Ends the drag. The stretch that it has selected is asked for, and a click without one takes the selection back.
    fn release(&mut self, context: &mut Context<'_, Self>) {
        let (press, dragged) = (self.press.take(), self.dragged.take());
        context.notify();
        if !matches!(press, Some(GraphPress::Stretch(_))) {
            return;
        }
        let analysis = self.analysis.read(context);
        let Ok(graph) = analysis.graph() else { return };
        let least = LEAST_DRAG * graph.view().milliseconds_per_pixel();
        if let Some(stretch) = dragged.filter(|stretch| stretch.length() >= least) {
            run_later(SELECT_STRETCH, stretch_arguments(stretch), context);
        } else if analysis.allocations().is_some() {
            run_later(SELECT_STRETCH, CommandArguments::default(), context);
        }
    }

    /// Returns the element that follows the pointer anywhere in the window until the button is released.
    fn render_press(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        self.press?;
        let (moved, released) = (context.entity(), context.entity());
        Some(pointer_capture(
            move |event, _, app| {
                let stretch = moved.update(app, |this, press_context| {
                    if event.pressed_button != Some(MouseButton::Left) {
                        // The button was released outside of the window.
                        this.release(press_context);
                    }
                    let x = this.x_of(event.position);
                    let press = this.press?;
                    let stretch = press.drag_to(this.analysis.read(press_context).graph().ok()?, x);
                    if matches!(press, GraphPress::Stretch(_)) {
                        // Nothing is asked before the button is released.
                        this.dragged = Some(stretch);
                        press_context.notify();
                        return None;
                    }
                    Some(stretch)
                });
                if let Some(dragged) = stretch {
                    run_later(SHOW_STRETCH, stretch_arguments(dragged), app);
                }
            },
            move |_, _, app| {
                released.update(app, |this, press_context| this.release(press_context));
            },
        ))
    }

    /// Returns `drawing`, which fills the element that it is put into. The graph tells how wide all of them are.
    fn render_drawing(&self, drawing: Drawing, theme: &Theme) -> impl IntoElement + use<> {
        let (recorded, read, drawn, paint_theme) = (Rc::clone(&self.bounds), self.analysis.clone(), self.analysis.clone(), theme.clone());
        let record = move |bounds: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            if drawing != Drawing::Graph {
                return;
            }
            recorded.set(Some(bounds));
            let width = f64::from(bounds.size.width).max(TimeView::LEAST_WIDTH);
            if read.read(app).graph().is_ok_and(|graph| (graph.view().width() - width).abs() > 0.5) {
                app.defer(move |later_app| read.update(later_app, |analysis, analysis_context| analysis.set_graph_width(width, analysis_context)));
            }
        };
        let paint = move |bounds: Bounds<Pixels>, (): (), window: &mut Window, app: &mut App| {
            let Ok(graph) = drawn.read(app).graph() else { return };
            let painter = GraphPainter { graph, theme: &paint_theme, bounds };
            match drawing {
                Drawing::Graph => painter.paint_graph(window),
                Drawing::Collections => painter.paint_collections(window),
                Drawing::Strip => painter.paint_strip(window),
                Drawing::Ruler => {
                    let labels = TimeLinePainter { view: graph.view(), theme: &paint_theme, bounds }.paint_ruler(window);
                    paint_labels(labels, bounds, to_color(paint_theme.colors.text_secondary), window, app);
                }
            }
        };
        canvas(record, paint).size_full()
    }

    /// Returns the stretch that is selected, or being selected.
    fn selected_stretch(&self, app: &App) -> Option<TimeSpan> {
        let selected = || self.analysis.read(app).allocations().map(|shown| TimeSpan::new(shown.times.0.into(), shown.times.1.into()));
        self.dragged.or_else(selected)
    }

    /// Returns what covers the time in view beside the stretch (MEMPROF-090).
    fn render_covers(&self, graph: &MemoryGraph, theme: &Theme, app: &App) -> Vec<AnyElement> {
        let Some(stretch) = self.selected_stretch(app) else { return Vec::new() };
        let view = graph.view();
        let [left, right] = [stretch.start(), stretch.end()].map(|time| view.x_of(time).clamp(0.0, view.width()));
        let cover = |name: &'static str, from: f64, to: f64| {
            let place = div().debug_selector(move || format!("memory-profiler-stretch-{name}")).absolute().top_0().bottom_0();
            place.left(Pixels::from(from)).w(Pixels::from(to - from)).bg(to_color(theme.colors.diagnostic_cover)).into_any_element()
        };
        vec![cover("before", 0.0, left), cover("after", right, view.width())]
    }

    /// Returns the row above the graph with how much was allocated in the selected stretch, at its place, once anything was recorded (MEMPROF-090).
    fn render_allocated(&self, graph: &MemoryGraph, theme: &Theme, app: &App) -> Option<Div> {
        let analysis = self.analysis.read(app);
        if !analysis.has_recorded_allocations() {
            return None;
        }
        let row = div().relative().flex_none().overflow_hidden().h(to_pixels(theme.metrics.diagnostic_ruler_height));
        let shown = analysis.allocations().filter(|_| self.dragged.is_none());
        let label = shown.zip(self.selected_stretch(app)).map(|(allocations, stretch)| {
            let view = graph.view();
            let [left, right] = [stretch.start(), stretch.end()].map(|time| view.x_of(time).clamp(0.0, view.width()));
            let place = div().debug_selector(|| "memory-profiler-allocated".to_owned()).absolute().top_0().flex().whitespace_nowrap();
            // A text that begins far to the right ends with the stretch, so that all of it can be read.
            let place = if left > view.width() / 2.0 { place.right(Pixels::from(view.width() - right)) } else { place.left(Pixels::from(left)) };
            place.child(render_allocated_text(allocations, stretch, theme, app))
        });
        Some(row.children(label))
    }

    /// Returns the graph with the labels in it, and what the mouse does there.
    fn render_plot(&self, graph: &MemoryGraph, theme: &Theme, context: &Context<'_, Self>) -> impl IntoElement + use<> {
        let secondary = to_color(theme.colors.text_secondary);
        let scale = div().absolute().top_0().left(px(2.0)).text_color(secondary).child(megabytes_text(nearest_whole(graph.scale())));
        let width = graph.view().width();
        let now = Some(graph.view().x_of(graph.now())).filter(|x| graph.is_running() && (0.0..width).contains(x));
        let now = now.map(|x| {
            let label = div().debug_selector(|| "memory-profiler-now".to_owned()).absolute().bottom_0().right(Pixels::from(width - x));
            label.pr(px(2.0)).text_color(secondary).child(NOW)
        });
        let message = (!graph.timeline().has_numbers()).then(|| {
            let text = if graph.is_running() { "The memory of the program is being measured..." } else { "Nothing was measured." };
            div().absolute().size_full().flex().items_center().justify_center().text_color(secondary).child(text)
        });
        div()
            .id("memory-profiler-graph")
            .debug_selector(|| "memory-profiler-graph".to_owned())
            .relative()
            .flex_none()
            .overflow_hidden()
            .h(to_pixels(theme.metrics.memory_profiler_graph_height))
            .on_mouse_down(MouseButton::Left, context.listener(|this, event: &MouseDownEvent, _, press_context| this.press(false, event, press_context)))
            .on_mouse_move(context.listener(|this, event: &MouseMoveEvent, _, move_context| {
                let Ok(moved) = this.analysis.read(move_context).graph() else { return };
                let time = moved.view().time_at(this.x_of(event.position));
                if moved.pointer() != Some(time) {
                    run_later(POINT_IN_GRAPH, time_arguments(time), move_context);
                }
            }))
            .on_hover(|is_hovered, _, hover_app| {
                if !is_hovered {
                    run_later(POINT_IN_GRAPH, CommandArguments::default(), hover_app);
                }
            })
            .on_scroll(context.listener(|this, event: &ScrollEvent, window, wheel_context| this.turn_wheel(event, window.line_height(), wheel_context)))
            .child(self.render_drawing(Drawing::Graph, theme))
            .children(self.render_covers(graph, theme, context))
            .children(message)
            .child(scale)
            .children(now)
            .children(self.render_snapshots(graph, theme, context))
    }

    /// Returns the upright lines of the snapshots in view with their names (MEMPROF-025).
    fn render_snapshots(&self, graph: &MemoryGraph, theme: &Theme, app: &App) -> Vec<AnyElement> {
        let (view, analysis) = (graph.view(), self.analysis.read(app));
        let places = analysis.snapshots().iter().filter_map(|snapshot| {
            let x = view.x_of(graph_time(snapshot)?);
            (0.0..view.width()).contains(&x).then_some((snapshot, x))
        });
        let marks = places.map(|(snapshot, x)| {
            let id = snapshot.id();
            let color = to_color(snapshot_color(id, &theme.colors));
            let label = div()
                .id(("memory-profiler-graph-snapshot", id.get()))
                .debug_selector(move || format!("memory-profiler-graph-snapshot-{}", id.get()))
                .absolute()
                .top_0()
                .left_0()
                .px(px(2.0))
                .bg(to_color(theme.colors.tool_window_background))
                .text_color(color)
                .whitespace_nowrap()
                .on_mouse_down(MouseButton::Left, |_, _, press_app| press_app.stop_propagation())
                .on_click(move |event, _, click_app| {
                    run_later(if event.click_count() > 1 { OPEN_SNAPSHOT } else { SELECT_SNAPSHOT }, snapshot_arguments(id), click_app);
                })
                .child(snapshot.name().to_owned());
            div().absolute().top_0().bottom_0().left(Pixels::from(x)).w(px(1.0)).bg(color).child(label).into_any_element()
        });
        marks.collect()
    }

    /// Returns the strip with the whole time and the frame around the part in view (MEMPROF-018).
    fn render_strip(&self, graph: &MemoryGraph, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let (view, strip, metrics) = (graph.view(), graph.strip(), &theme.metrics);
        let (left, right) = (strip.x_of(view.start()).clamp(0.0, strip.width()), strip.x_of(view.end()).clamp(0.0, strip.width()));
        let color = to_color(theme.colors.memory_profiler_sum);
        let end = || div().absolute().top_0().bottom_0().w(to_pixels(metrics.memory_profiler_strip_handle)).bg(color);
        let frame = div()
            .debug_selector(|| "memory-profiler-strip-frame".to_owned())
            .absolute()
            .top_0()
            .bottom_0()
            .left(Pixels::from(left))
            .w(Pixels::from((right - left).max(1.0)))
            .border_1()
            .border_color(color)
            .child(end().left_0())
            .child(end().right_0());
        div()
            .debug_selector(|| "memory-profiler-strip".to_owned())
            .relative()
            .flex_none()
            .overflow_hidden()
            .h(to_pixels(metrics.memory_profiler_strip_height))
            .bg(to_color(theme.colors.diagnostic_grid))
            .on_mouse_down(MouseButton::Left, context.listener(|this, event: &MouseDownEvent, _, press_context| this.press(true, event, press_context)))
            .child(self.render_drawing(Drawing::Strip, theme))
            .child(frame)
    }
}

/// Returns the legend of `graph`: each area with its mark and its size, the highest one first (MEMPROF-022).
fn render_legend(graph: &MemoryGraph, theme: &Theme) -> Div {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let gap = to_pixels(metrics.list_cell_inset);
    let sizes = graph.legend_sizes();
    let mark = to_pixels(metrics.memory_profiler_mark_size);
    let text_of = |bytes: Option<u64>| bytes.map_or_else(|| "-".to_owned(), megabytes_text);
    let row = |selector: &'static str, label: &'static str, bytes: Option<u64>| {
        let name = div().flex_1().min_w_0().truncate().child(label);
        (div().debug_selector(move || format!("memory-profiler-legend-{selector}")).flex().items_center().gap(gap), name, text_of(bytes))
    };
    let shown: Vec<MemoryArea> = graph.areas().collect();
    let areas = MemoryArea::ALL.into_iter().rev().filter(|area| shown.contains(area)).map(|area| {
        let bytes = sizes.and_then(|known| known.each().find(|(other, _)| *other == area)).map(|(_, bytes)| bytes);
        let (line, name, text) = row(area.name(), area.label(), bytes);
        line.child(div().flex_none().size(mark).bg(to_color(area.color(colors)))).child(name).child(text)
    });
    let sum_of_areas = sizes.map(|known| known.each().filter(|(area, _)| shown.contains(area)).fold(0_u64, |sum, (_, bytes)| sum.saturating_add(bytes)));
    let (line, name, text) = row("total", "Total", sum_of_areas);
    let total = line.child(div().flex_none().w(mark).h(px(2.0)).bg(to_color(colors.memory_profiler_sum))).child(name).child(text);
    let heading = match graph.pointer() {
        Some(time) => format!("At {}", minutes_text(time.whole_milliseconds())),
        None if graph.is_running() => "Now".to_owned(),
        None => "At the end".to_owned(),
    };
    div()
        .debug_selector(|| "memory-profiler-legend".to_owned())
        .flex_none()
        .w(to_pixels(metrics.memory_profiler_legend_width))
        .px(gap)
        .flex()
        .flex_col()
        .child(div().text_color(to_color(colors.text_secondary)).child(heading))
        .children(areas)
        .child(total)
}

/// Returns how much was allocated in `stretch` as a link to the views of `shown`, or why that is not known.
fn render_allocated_text(shown: &ShownAllocations, stretch: TimeSpan, theme: &Theme, app: &App) -> AnyElement {
    let line = |text: String| div().text_color(to_color(theme.colors.text_secondary)).child(text).into_any_element();
    if shown.share == RecordedShare::Nothing {
        return line(NOTHING_RECORDED.to_owned());
    }
    match (shown.problem(), shown.answered()) {
        (Some(problem), _) => line(problem.to_owned()),
        (None, None) => line("Counting the allocations...".to_owned()),
        (None, Some(answer)) => {
            let text = format!("About {} allocated", size_text(answer.total.bytes));
            command_link(SHOW_ALLOCATIONS, "stretch", &text, stretch_arguments(stretch), theme, app).into_any_element()
        }
    }
}

/// Returns the arguments that name `stretch`, in milliseconds since the session began.
pub(crate) fn stretch_arguments(stretch: TimeSpan) -> CommandArguments {
    let time = |end: SessionTime| format!("{:.3}", end.milliseconds());
    CommandArguments::default().with("start", time(stretch.start())).with("end", time(stretch.end()))
}

/// Returns the argument that names `time`.
fn time_arguments(time: SessionTime) -> CommandArguments {
    CommandArguments::default().with("time", format!("{:.3}", time.milliseconds()))
}

/// Returns the argument that names the snapshot `id`.
fn snapshot_arguments(id: MemorySnapshotId) -> CommandArguments {
    CommandArguments::default().with("snapshot", id.get().to_string())
}

impl Render for GraphArea {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let Ok(graph) = self.analysis.read(context).graph() else { return div() };
        let metrics = &theme.metrics;
        let track = div().flex_none().h(to_pixels(metrics.memory_profiler_collection_height)).child(self.render_drawing(Drawing::Collections, &theme));
        let ruler = div().flex_none().h(to_pixels(metrics.diagnostic_ruler_height)).child(self.render_drawing(Drawing::Ruler, &theme));
        let column = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .children(self.render_allocated(graph, &theme, context))
            .child(self.render_plot(graph, &theme, context))
            .child(track)
            .child(ruler)
            .child(self.render_strip(graph, &theme, context));
        div().relative().flex().child(column).child(render_legend(graph, &theme)).children(self.render_press(context))
    }
}
