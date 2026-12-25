//! The [`TimeArea`] type: the ruler, the graphs and their scroll bar (DIAGTOOLS-020 to DIAGTOOLS-052).

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, EventEmitter, Font, FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Subscription, TextRun, Window, anchored, canvas, deferred, div, point, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, FileAccess, ListScrollBar, icon, pointer_capture, to_color, to_pixels, triangle};

use crate::{
    diagnostic_tools::DiagnosticTools,
    graph_kind::GraphKind,
    graph_pointer::GraphPointer,
    time_painter::{TimePainter, paint_labels},
    time_press::{TimePress, handle_times, page_towards, scroll_thumb, track_width},
    time_text::grouped,
    time_view::TimeView,
    window_commands::{TOGGLE_GRAPH, run},
};

/// How much is drawn above the parts of the window that are drawn after it.
const BOX_PRIORITY: usize = 2;

/// What the marks in the legend of the memory are called: the garbage collections, the snapshots and the line.
const LEGEND_NAMES: (&str, &str, &str) = ("GC", "Snapshot", "Private Bytes");

/// What the time line asks of the window that it is in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TimeAreaEvent {
    /// The user asked for the context menu at this place in the window.
    MenuRequested(Point<Pixels>),
}

/// The ruler, the graphs below it and the scroll bar. What was collected and what of it is in view belongs to [`DiagnosticTools`]; everything that the mouse
/// does here runs a command. It draws again only when something was collected or changed while it is in view.
#[derive(Debug)]
pub(crate) struct TimeArea {
    /// What was collected.
    tools: Entity<DiagnosticTools>,
    /// Where the ruler was drawn last, which is where the graphs are from the left and as wide as they are.
    ruler: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// What the pressed button began.
    press: Option<TimePress>,
    /// The pointer over a graph, and its place in the window.
    pointer: Option<(GraphPointer, Point<Pixels>)>,
    /// How far the graphs are scrolled down when they do not all fit.
    scroll: ScrollHandle,
    /// The scroll bar for that.
    scroll_bar: ListScrollBar,
    /// The subscription to what is collected.
    _subscription: Subscription,
}

impl EventEmitter<TimeAreaEvent> for TimeArea {}

impl TimeArea {
    /// Creates the time line of `tools`.
    pub(crate) fn new(tools: &Entity<DiagnosticTools>, context: &mut Context<'_, Self>) -> Self {
        Self {
            tools: tools.clone(),
            ruler: Rc::default(),
            press: None,
            pointer: None,
            scroll: ScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            _subscription: context.observe(tools, |_, _, observer_context| observer_context.notify()),
        }
    }

    /// Returns the lines of the box beside the pointer while there is one, for whoever it is shown or told to right now.
    pub(crate) fn box_lines(&self, app: &App) -> Option<Vec<String>> {
        let tools = self.tools.read(app);
        let (pointer, _) = self.pointer.filter(|(over, _)| !tools.is_folded(over.graph))?;
        pointer.box_lines(tools, &ActiveTheme::of(app).metrics, &FileAccess::now(app))
    }

    /// Returns the lower left corner of the ruler, where a menu opens that was not asked for with the mouse.
    pub(crate) fn menu_origin(&self) -> Option<Point<Pixels>> {
        self.ruler.get().map(|ruler| point(ruler.left(), ruler.bottom()))
    }

    /// Returns how many pixels `position` is right of the left edge of the graphs.
    fn x_of(&self, position: Point<Pixels>) -> f64 {
        self.ruler.get().map_or(0.0, |ruler| f64::from(position.x - ruler.left()))
    }

    /// Returns how many pixels `position` is right of the left edge of the scroll bar.
    fn bar_x_of(&self, position: Point<Pixels>, app: &App) -> f64 {
        self.x_of(position) + f64::from(ActiveTheme::of(app).metrics.diagnostic_graph_side.get())
    }

    /// Begins what a press on `graph`, or on the ruler without one, stands for.
    fn press_time(&mut self, graph: Option<GraphKind>, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        let (x, tools) = (self.x_of(event.position), self.tools.read(context));
        let on_ruler = || TimePress::on_ruler(tools, x, &ActiveTheme::of(context).metrics);
        self.press = Some(graph.map_or_else(on_ruler, |pressed| TimePress::on_graph(tools, pressed, x)));
        context.notify();
    }

    /// Begins a drag of the scroll bar's thumb, or scrolls a page when the press is beside it.
    fn press_bar(&mut self, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        let x = self.bar_x_of(event.position, context);
        let (tools, metrics) = (self.tools.read(context), ActiveTheme::of(context).metrics);
        let thumb = scroll_thumb(tools, &metrics);
        if thumb.contains(Pixels::from(x).into()) {
            self.press = Some(TimePress::Scroll(x - f64::from(thumb.start)));
            context.notify();
        } else {
            let (command, arguments) = page_towards(tools, x, &metrics);
            context.defer(move |app| run(command, &arguments, app));
        }
    }

    /// Takes note of the pointer at `position` over `graph`, whose upper edge is at `top`.
    fn hover(&mut self, graph: GraphKind, position: Point<Pixels>, top: Pixels, context: &mut Context<'_, Self>) {
        let pointer = GraphPointer { graph, x: self.x_of(position), y: f64::from(position.y - top) };
        if self.pointer != Some((pointer, position)) {
            self.pointer = Some((pointer, position));
            context.notify();
        }
    }

    /// Takes note that the pointer has left `graph`, and may be over another one already.
    fn leave(&mut self, graph: GraphKind, context: &mut Context<'_, Self>) {
        if self.pointer.is_some_and(|(over, _)| over.graph == graph) {
            self.pointer = None;
            context.notify();
        }
    }

    /// Returns the element that follows the pointer anywhere in the window until the button is released.
    fn render_press(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        self.press?;
        let (moved, released) = (context.entity(), context.entity());
        Some(pointer_capture(
            move |event, _, app| {
                let command = moved.update(app, |this, press_context| {
                    if event.pressed_button != Some(MouseButton::Left) {
                        // The button was released outside of the window.
                        this.press = None;
                        press_context.notify();
                    }
                    let is_bar = matches!(this.press, Some(TimePress::Scroll(_)));
                    let x = if is_bar { this.bar_x_of(event.position, press_context) } else { this.x_of(event.position) };
                    let metrics = ActiveTheme::of(press_context).metrics;
                    this.press.as_mut()?.drag_to(this.tools.read(press_context), x, &metrics)
                });
                if let Some((command, arguments)) = command {
                    run(command, &arguments, app);
                }
            },
            move |_, _, app| {
                let press = released.update(app, |this, press_context| {
                    press_context.notify();
                    this.press.take()
                });
                if let Some((command, arguments)) = press.and_then(TimePress::click) {
                    run(command, &arguments, app);
                }
            },
        ))
    }

    /// Returns `row`, a row of the ruler or of `graph`, with what the left and the right button do in it.
    fn with_buttons(row: Div, graph: Option<GraphKind>, context: &Context<'_, Self>) -> Div {
        row.on_mouse_down(
            MouseButton::Left,
            context.listener(move |this, event: &MouseDownEvent, _, press_context| this.press_time(graph, event, press_context)),
        )
        .on_mouse_down(
            MouseButton::Right,
            context.listener(|_, event: &MouseDownEvent, _, press_context| press_context.emit(TimeAreaEvent::MenuRequested(event.position))),
        )
    }

    /// Returns the ruler with the handles of the selection (DIAGTOOLS-022, DIAGTOOLS-030).
    fn render_ruler(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let (metrics, tools) = (&theme.metrics, self.tools.read(context));
        let side = to_pixels(metrics.diagnostic_graph_side);
        let (recorded, read, painted) = (Rc::clone(&self.ruler), self.tools.clone(), self.tools.clone());
        let record = move |bounds: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            recorded.set(Some(bounds));
            // The view is never narrower than that. Telling it less would change nothing, and be told again with every frame.
            let width = f64::from(bounds.size.width).max(TimeView::LEAST_WIDTH);
            if (read.read(app).view().width() - width).abs() > 0.5 {
                app.defer(move |later_app| read.update(later_app, |collected, tools_context| collected.set_width(width, tools_context)));
            }
        };
        let (paint_theme, label_color) = (theme.clone(), to_color(theme.colors.text_secondary));
        let paint = move |bounds: Bounds<Pixels>, (): (), window: &mut Window, app: &mut App| {
            let labels = TimePainter { tools: painted.read(app), theme: &paint_theme, bounds }.paint_ruler(window);
            paint_labels(labels, bounds, label_color, window, app);
        };
        let ruler = div().debug_selector(|| "diagnostic-tools-ruler".to_owned()).absolute().top_0().bottom_0().left(side).right(side);
        let ends = handle_times(tools);
        let handles = [("diagnostic-tools-handle-start", ends.start()), ("diagnostic-tools-handle-end", ends.end())].map(|(selector, time)| {
            let x = tools.view().x_of(time);
            let handle = div().debug_selector(move || selector.to_owned()).absolute().top_0().bottom_0().w(to_pixels(metrics.diagnostic_handle_width));
            let left = side + Pixels::from(x) - to_pixels(metrics.diagnostic_handle_width) / 2.0;
            // An end that is out of view has no handle; rounding does not take away one at the edge.
            (-0.5..=tools.view().width() + 0.5).contains(&x).then(|| handle.left(left).bg(to_color(theme.colors.diagnostic_handle)))
        });
        Self::with_buttons(div(), None, context)
            .relative()
            .flex_none()
            .h(to_pixels(metrics.diagnostic_ruler_height))
            .child(ruler.child(canvas(record, paint).size_full()).children(Self::render_covers(tools).into_iter().flatten()))
            .children(handles.into_iter().flatten())
    }

    /// Returns the elements that say to tests where the covers beside the selection are, which are painted with the ruler (DIAGTOOLS-031).
    fn render_covers(tools: &DiagnosticTools) -> Option<[Div; 2]> {
        let selection = tools.selection()?;
        let width = tools.view().width();
        let inside = |time| Pixels::from(tools.view().x_of(time).clamp(0.0, width));
        let (start, end) = (inside(selection.start()), inside(selection.end()));
        let cover = |selector: &'static str| div().debug_selector(move || selector.to_owned()).absolute().top_0().bottom_0();
        Some([cover("diagnostic-tools-cover-start").left_0().w(start), cover("diagnostic-tools-cover-end").left(end).right_0()])
    }

    /// Returns the heading of `graph`, which folds it, and the graph unless it is folded (DIAGTOOLS-040).
    fn render_graph(&self, graph: GraphKind, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let (metrics, tools) = (&theme.metrics, self.tools.read(context));
        let is_folded = tools.is_folded(graph);
        let has_values = tools.measurement(graph).is_some_and(|measurement| measurement.values.latest().is_some());
        let name = graph.name();
        let heading = div()
            .id(("diagnostic-tools-heading", u64::from(graph == GraphKind::Memory) + 2 * u64::from(graph == GraphKind::Processor)))
            .debug_selector(move || format!("diagnostic-tools-heading-{name}"))
            .flex()
            .flex_none()
            .items_center()
            .h(to_pixels(metrics.diagnostic_graph_heading_height))
            .px(to_pixels(metrics.list_cell_inset))
            .gap(to_pixels(metrics.list_cell_inset))
            .on_click(move |_, _, click_app| {
                let arguments = CommandArguments::default().with("graph", name);
                click_app.defer(move |app| run(TOGGLE_GRAPH, &arguments, app));
            })
            .child(icon(if is_folded { "chevron-collapsed" } else { "chevron-expanded" }, window))
            .child(div().flex_none().font_weight(FontWeight::BOLD).whitespace_nowrap().child(graph.heading(has_values)));
        let legend =
            (graph == GraphKind::Memory && !is_folded).then(|| render_legend(theme, self.has_room_for_names(graph.heading(has_values), theme, window)));
        let column = div().flex().flex_col().flex_none().child(heading.children(legend));
        if is_folded { column } else { column.child(self.render_plot(graph, theme, window, context)) }
    }

    /// Returns whether the names of the legend fit beside `heading`, in the width that was drawn last (DIAGTOOLS-041).
    fn has_room_for_names(&self, heading: &'static str, theme: &Theme, window: &Window) -> bool {
        let (style, metrics) = (window.text_style(), &theme.metrics);
        let font_size = style.font_size.to_pixels(window.rem_size());
        let width = |text: &'static str, font: Font| {
            let run = TextRun { len: text.len(), font, color: style.color, background_color: None, underline: None, strikethrough: None };
            window.text_system().shape_line(SharedString::new_static(text), font_size, &[run], None).width
        };
        let (first, second, third) = LEGEND_NAMES;
        let names: Pixels = [first, second, third].into_iter().map(|name| width(name, style.font())).sum();
        // The triangle that folds the graph, the three marks and what is free around and between all of them.
        let marks = to_pixels(metrics.diagnostic_legend_dot) * 4.0 + to_pixels(metrics.list_cell_inset) * 9.0;
        let room = self.ruler.get().map_or(px(0.0), |ruler| ruler.size.width + to_pixels(metrics.diagnostic_graph_side) * 2.0);
        width(heading, style.font().bold()) + names + marks <= room
    }

    /// Returns `graph` with the numbers of its scale at both sides.
    fn render_plot(&self, graph: GraphKind, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Stateful<Div> {
        let (metrics, tools, name) = (&theme.metrics, self.tools.read(context), graph.name());
        let side = to_pixels(metrics.diagnostic_graph_side);
        let place: Rc<Cell<Pixels>> = Rc::default();
        let (recorded, painted, paint_theme) = (Rc::clone(&place), self.tools.clone(), theme.clone());
        let pointer = self.pointer.map(|(over, _)| over);
        let paint = move |bounds: Bounds<Pixels>, (): (), painted_window: &mut Window, app: &mut App| {
            TimePainter { tools: painted.read(app), theme: &paint_theme, bounds }.paint_graph(graph, pointer, painted_window);
        };
        let problem = tools.measurement(graph).and_then(|measurement| measurement.problem.clone()).map(|text| {
            let sentence = div().debug_selector(move || format!("diagnostic-tools-problem-{name}")).min_w_0().text_center().child(text);
            let room = div().absolute().size_full().overflow_hidden().flex().items_center().justify_center();
            room.text_color(to_color(theme.colors.text_secondary)).child(sentence)
        });
        let plot = div()
            .debug_selector(move || format!("diagnostic-tools-graph-{name}"))
            .absolute()
            .top_0()
            .bottom_0()
            .left(side)
            .right(side)
            .child(canvas(move |bounds, _, _| recorded.set(bounds.top()), paint).size_full())
            .children(problem);
        let sides = if graph == GraphKind::Events {
            let sign = div().absolute().top_0().bottom_0().left_0().w(side).flex().items_center().justify_center();
            vec![sign.child(icon("break-all", window))]
        } else {
            let numbers = || div().absolute().top_0().bottom_0().w(side).px(to_pixels(metrics.list_cell_inset)).flex().flex_col().justify_between();
            let largest = grouped(tools.scale(graph));
            let filled = |column: Div| column.text_color(to_color(theme.colors.text_secondary)).child(largest.clone()).child("0");
            vec![filled(numbers().left_0().items_end()), filled(numbers().right_0())]
        };
        Self::with_buttons(div(), Some(graph), context)
            .id(name)
            .relative()
            .flex_none()
            .h(to_pixels(graph.height(metrics)))
            .on_mouse_move(context.listener(move |this, event: &MouseMoveEvent, _, move_context| this.hover(graph, event.position, place.get(), move_context)))
            .on_hover(context.listener(move |this, is_hovered: &bool, _, hover_context| {
                if !is_hovered {
                    this.leave(graph, hover_context);
                }
            }))
            .children(sides)
            .child(plot)
    }

    /// Returns the scroll bar while the session is longer than the view (DIAGTOOLS-025).
    fn render_bar(&self, theme: &Theme, context: &Context<'_, Self>) -> Option<Div> {
        let (metrics, tools) = (&theme.metrics, self.tools.read(context));
        if !tools.view().is_longer_session(tools.now()) {
            return None;
        }
        let thumb = scroll_thumb(tools, metrics);
        let inset = (metrics.editor_scroll_bar_width.get() - metrics.editor_scroll_thumb_width.get()) / 2.0;
        let bar = div()
            .debug_selector(|| "diagnostic-tools-scroll-bar".to_owned())
            .relative()
            .flex_none()
            .w(Pixels::from(track_width(tools, metrics)))
            .h(to_pixels(metrics.editor_scroll_bar_width))
            .bg(to_color(theme.colors.scroll_bar_track))
            .on_mouse_down(MouseButton::Left, context.listener(|this, event: &MouseDownEvent, _, press_context| this.press_bar(event, press_context)));
        let shape = div()
            .debug_selector(|| "diagnostic-tools-scroll-thumb".to_owned())
            .absolute()
            .top(px(inset))
            .left(px(thumb.start))
            .w(px(thumb.length))
            .h(to_pixels(metrics.editor_scroll_thumb_width))
            .bg(to_color(theme.colors.scroll_bar_thumb));
        Some(bar.child(shape))
    }

    /// Returns the box beside the pointer (DIAGTOOLS-047, DIAGTOOLS-051).
    fn render_box(&self, theme: &Theme, context: &Context<'_, Self>) -> Option<AnyElement> {
        let lines = self.box_lines(context)?;
        let (_, position) = self.pointer?;
        let (colors, gap) = (&theme.colors, to_pixels(theme.metrics.diagnostic_legend_dot));
        let shown = div()
            .debug_selector(|| "diagnostic-tools-box".to_owned())
            .flex()
            .flex_col()
            .p(to_pixels(theme.metrics.list_cell_inset))
            .border_1()
            .border_color(to_color(colors.tooltip_dark_border))
            .bg(to_color(colors.tooltip_dark_fill))
            .text_color(to_color(colors.tooltip_dark_text))
            .whitespace_nowrap()
            .children(lines);
        Some(deferred(anchored().position(position + point(gap, gap)).snap_to_window().child(shown)).with_priority(BOX_PRIORITY).into_any_element())
    }
}

impl Render for TimeArea {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let is_scrolling = self.scroll_bar.is_needed(&self.scroll);
        let right = px(if is_scrolling { ListScrollBar::WIDTH } else { 0.0 });
        let graphs = self.tools.read(context).graphs();
        let column = div().flex().flex_col().pr(right).children(graphs.map(|graph| self.render_graph(graph, &theme, window, context)));
        let scrolled = div().id("diagnostic-tools-graphs").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(column);
        let scroll_bar = is_scrolling
            .then(|| self.scroll_bar.render(&self.scroll, "diagnostic-tools-graphs-scroll-bar", |this: &mut Self| &mut this.scroll_bar, &theme, context));
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .child(div().flex_none().pr(right).child(self.render_ruler(&theme, context)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(scrolled)
                    .child(self.scroll_bar.keep_in_step(&self.scroll, is_scrolling, context))
                    .children(scroll_bar),
            )
            .children(self.render_bar(&theme, context))
            .children(self.render_box(&theme, context))
            .children(self.render_press(context))
    }
}

/// Returns the legend of the memory: each mark with its name, or only the marks (DIAGTOOLS-041).
fn render_legend(theme: &Theme, has_names: bool) -> Div {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let gap = to_pixels(metrics.list_cell_inset);
    let entry = |mark: AnyElement, name: &'static str, color: ThemeColor| {
        let text = has_names.then(|| div().flex_none().whitespace_nowrap().text_color(to_color(color)).child(name));
        div().flex().flex_none().items_center().gap(gap).child(mark).children(text)
    };
    let pointing_down = |color: ThemeColor| {
        let shape = triangle(|bounds| [bounds.origin, bounds.top_right(), point(bounds.center().x, bounds.bottom())], to_color(color));
        let (width, height) = (to_pixels(metrics.diagnostic_collection_width), to_pixels(metrics.diagnostic_collection_height));
        shape.flex_none().w(width).h(height).into_any_element()
    };
    let dot = to_pixels(metrics.diagnostic_legend_dot);
    let line = div().flex_none().size(dot).rounded_full().bg(to_color(colors.diagnostic_graph)).into_any_element();
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .debug_selector(move || format!("diagnostic-tools-legend-{}", if has_names { "names" } else { "marks" }))
        .justify_end()
        .gap(gap)
        .child(entry(pointing_down(colors.diagnostic_collection), LEGEND_NAMES.0, colors.text_primary))
        // Snapshots come with a later stage.
        .child(entry(pointing_down(colors.not_implemented_text), LEGEND_NAMES.1, colors.not_implemented_text))
        .child(entry(line, LEGEND_NAMES.2, colors.text_primary))
}
