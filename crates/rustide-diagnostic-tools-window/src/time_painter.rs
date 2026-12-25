//! Painting the ruler and the graphs. All of it costs as much as they are wide, however long the session is (DIAGTOOLS-110).

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Hsla, PathBuilder, Pixels, Point, SharedString, TextAlign, TextRun, Window, fill, outline, point, px, quad, size,
};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::to_color;

use crate::{
    diagnostic_tools::DiagnosticTools,
    graph_kind::GraphKind,
    graph_pointer::GraphPointer,
    ruler_scale::{MarkSize, RulerScale},
    session_time::SessionTime,
    time_text::ruler_label,
    value_series::{GraphPoint, ValueSeries},
};

/// How thick a line is.
const LINE: Pixels = px(1.0);

/// Paints the ruler or one graph.
pub(crate) struct TimePainter<'paint> {
    /// What was collected.
    pub(crate) tools: &'paint DiagnosticTools,
    /// The colors and the sizes.
    pub(crate) theme: &'paint Theme,
    /// Where the ruler or the graph is, as wide as the view.
    pub(crate) bounds: Bounds<Pixels>,
}

impl TimePainter<'_> {
    /// Paints the ruler, and returns its labels for [`paint_labels`], each with where it begins (DIAGTOOLS-022, DIAGTOOLS-023).
    pub(crate) fn paint_ruler(&self, window: &mut Window) -> Vec<(Pixels, String)> {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let view = self.tools.view();
        let scale = RulerScale::at(view.milliseconds_per_pixel());
        let mut labels = Vec::new();
        for mark in scale.marks(view) {
            let length = match mark.size {
                MarkSize::Short => to_height(metrics.diagnostic_ruler_short_mark),
                MarkSize::Long => to_height(metrics.diagnostic_ruler_long_mark),
                MarkSize::Full => {
                    labels.push((self.x_of(mark.time) + to_height(metrics.diagnostic_ruler_label_gap), ruler_label(mark.time, scale.label_distance())));
                    self.bounds.size.height
                }
            };
            self.upright_line(self.x_of(mark.time), self.bounds.bottom() - length, self.bounds.bottom(), to_color(colors.diagnostic_ruler_mark), window);
        }
        for y in [self.bounds.top(), self.bounds.bottom() - LINE] {
            window.paint_quad(fill(Bounds::new(point(self.bounds.left(), y), size(self.bounds.size.width, LINE)), to_color(colors.diagnostic_line)));
        }
        self.paint_covers(window);
        labels
    }

    /// Paints `graph` with the grid behind it, and what belongs to `pointer` when that is over it.
    pub(crate) fn paint_graph(&self, graph: GraphKind, pointer: Option<GraphPointer>, window: &mut Window) {
        let pointer = pointer.filter(|over| over.graph == graph);
        window.with_content_mask(Some(ContentMask { bounds: self.bounds }), |masked| {
            self.paint_grid(masked);
            match graph {
                GraphKind::Events => self.paint_stretches(pointer, masked),
                GraphKind::Memory | GraphKind::Processor => {
                    if let Some(measurement) = self.tools.measurement(graph) {
                        self.paint_values(&measurement.values, self.tools.scale(graph), masked);
                    }
                    if graph == GraphKind::Memory {
                        self.paint_collections(masked);
                    }
                }
            }
            self.paint_covers(masked);
            if let Some(over) = pointer {
                self.paint_pointer(over, masked);
            }
        });
        window.paint_quad(outline(self.bounds, to_color(self.theme.colors.diagnostic_line), BorderStyle::Solid));
    }

    /// Returns where `time` is.
    fn x_of(&self, time: SessionTime) -> Pixels {
        self.bounds.left() + Pixels::from(self.tools.view().x_of(time))
    }

    /// Returns how high `value` is drawn with `scale` as the largest value.
    fn y_of(&self, value: f64, scale: f64) -> Pixels {
        self.bounds.bottom() - Pixels::from(value / scale * f64::from(self.bounds.size.height))
    }

    /// Returns the times of the long lines of the ruler, which go on through the graphs.
    fn grid_times(&self) -> impl Iterator<Item = SessionTime> {
        let view = self.tools.view();
        let marks = RulerScale::at(view.milliseconds_per_pixel()).marks(view);
        marks.into_iter().filter(|mark| mark.size == MarkSize::Full).map(|mark| mark.time)
    }

    /// Paints a line one pixel wide from `top` to `bottom`.
    fn upright_line(&self, x: Pixels, top: Pixels, bottom: Pixels, color: Hsla, window: &mut Window) {
        if x >= self.bounds.left() && x < self.bounds.right() {
            window.paint_quad(fill(Bounds::from_corners(point(x, top), point(x + LINE, bottom)), color));
        }
    }

    /// Paints the lines behind a graph.
    fn paint_grid(&self, window: &mut Window) {
        let color = to_color(self.theme.colors.diagnostic_grid);
        self.grid_times().for_each(|time| self.upright_line(self.x_of(time), self.bounds.top(), self.bounds.bottom(), color, window));
    }

    /// Paints the area of a graph, the grid over it, the line on it, and a dot at each value when they are far apart (DIAGTOOLS-041, DIAGTOOLS-046).
    fn paint_values(&self, values: &ValueSeries, scale: f64, window: &mut Window) {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let view = self.tools.view();
        let has_dots = values.has_dots(view);
        for run in values.runs(view) {
            let corners: Vec<Point<Pixels>> =
                run.iter().map(|GraphPoint { x, value }| point(self.bounds.left() + Pixels::from(*x), self.y_of(*value, scale))).collect();
            let (Some(first), Some(last)) = (corners.first(), corners.last()) else { continue };
            let feet = [point(last.x, self.bounds.bottom()), point(first.x, self.bounds.bottom())];
            let area: Vec<Point<Pixels>> = corners.iter().copied().chain(feet).collect();
            paint_shape(PathBuilder::fill(), &area, true, to_color(colors.diagnostic_area), window);
            for time in self.grid_times().filter(|time| (first.x..=last.x).contains(&self.x_of(*time))) {
                if let Some(value) = values.value_at(time) {
                    self.upright_line(self.x_of(time), self.y_of(value, scale), self.bounds.bottom(), to_color(colors.diagnostic_grid_over_area), window);
                }
            }
            paint_shape(PathBuilder::stroke(LINE), &corners, false, to_color(colors.diagnostic_graph), window);
            if has_dots {
                for corner in &corners {
                    paint_dot(*corner, metrics.diagnostic_value_dot, to_color(colors.diagnostic_graph), window);
                }
            }
        }
    }

    /// Paints the marks of the garbage collections at the upper edge (DIAGTOOLS-043).
    fn paint_collections(&self, window: &mut Window) {
        let metrics = &self.theme.metrics;
        let (half, height) = (to_height(metrics.diagnostic_collection_width) / 2.0, to_height(metrics.diagnostic_collection_height));
        for mark in self.tools.collections().drawn(self.tools.view()) {
            let (x, top) = (self.x_of(mark.time), self.bounds.top());
            let corners = [point(x - half, top), point(x + half, top), point(x, top + height)];
            paint_shape(PathBuilder::fill(), &corners, true, to_color(self.theme.colors.diagnostic_collection), window);
        }
    }

    /// Paints the bars of the stretches that the program ran, with colored edges while `pointer` is over the track (DIAGTOOLS-050, DIAGTOOLS-051).
    fn paint_stretches(&self, pointer: Option<GraphPointer>, window: &mut Window) {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let height = to_height(metrics.diagnostic_bar_height);
        let top = self.bounds.top() + (self.bounds.size.height - height) / 2.0;
        let bar_event = pointer.and_then(|over| over.stretch(self.tools)).map(|stretch| stretch.event);
        for stretch in self.tools.stretches().drawn(self.tools.view()) {
            let left = self.x_of(stretch.span.start());
            // One pixel stays free before the next bar, and a stretch without a length can still be seen.
            let width = (self.x_of(stretch.span.end()) - left - LINE).max(LINE);
            window.paint_quad(fill(Bounds::new(point(left, top), size(width, height)), to_color(colors.diagnostic_bar)));
            if pointer.is_some() {
                let edge = if bar_event == Some(stretch.event) { metrics.diagnostic_bar_edge_pointed } else { metrics.diagnostic_bar_edge };
                window.paint_quad(fill(Bounds::new(point(left, top), size(width, to_height(edge))), to_color(stretch.kind.edge_color(colors))));
            }
        }
    }

    /// Covers what lies outside of the selection (DIAGTOOLS-031).
    fn paint_covers(&self, window: &mut Window) {
        let Some(selection) = self.tools.selection() else { return };
        let inside = |time: SessionTime| self.x_of(time).clamp(self.bounds.left(), self.bounds.right());
        let covers = [(self.bounds.left(), inside(selection.start())), (inside(selection.end()), self.bounds.right())];
        for (left, right) in covers.into_iter().filter(|(left, right)| left < right) {
            let cover = Bounds::from_corners(point(left, self.bounds.top()), point(right, self.bounds.bottom()));
            window.paint_quad(fill(cover, to_color(self.theme.colors.diagnostic_cover)));
        }
    }

    /// Paints the line under the pointer, and the dot where it meets the line of the graph (DIAGTOOLS-047).
    fn paint_pointer(&self, pointer: GraphPointer, window: &mut Window) {
        if pointer.graph == GraphKind::Events {
            return;
        }
        let x = self.bounds.left() + Pixels::from(pointer.x);
        self.upright_line(x, self.bounds.top(), self.bounds.bottom(), to_color(self.theme.colors.diagnostic_pointer_line), window);
        if let Some(value) = pointer.value(self.tools) {
            let place = point(x, self.y_of(value, self.tools.scale(pointer.graph)));
            paint_dot(place, self.theme.metrics.diagnostic_pointer_dot, to_color(self.theme.colors.diagnostic_graph), window);
        }
    }
}

/// Paints the labels of the ruler in `color`, each with the place where it begins, near the upper edge of `bounds` and not beyond it.
pub(crate) fn paint_labels(labels: Vec<(Pixels, String)>, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window, app: &mut App) {
    let style = window.text_style();
    let (font_size, line_height) = (style.font_size.to_pixels(window.rem_size()), window.line_height());
    window.with_content_mask(Some(ContentMask { bounds }), |masked| {
        for (x, text) in labels {
            let run = TextRun { len: text.len(), font: style.font(), color, background_color: None, underline: None, strikethrough: None };
            let line = masked.text_system().shape_line(SharedString::from(text), font_size, &[run], None);
            if let Err(error) = line.paint(point(x, bounds.top()), line_height, TextAlign::Left, None, masked, app) {
                tracing::debug!(%error, "a label of the ruler could not be painted");
            }
        }
    });
}

/// Returns a size of the theme in pixels.
const fn to_height(length: LogicalPixels) -> Pixels {
    px(length.get())
}

/// Paints a round dot around `middle`.
fn paint_dot(middle: Point<Pixels>, diameter: LogicalPixels, color: Hsla, window: &mut Window) {
    let length = to_height(diameter);
    let bounds = Bounds::centered_at(middle, size(length, length));
    window.paint_quad(quad(bounds, length / 2.0, color, px(0.0), color, BorderStyle::Solid));
}

/// Paints the line or the area with `corners`, as the new path `builder` says. The line goes back to its beginning if `is_closed`.
fn paint_shape(mut builder: PathBuilder, corners: &[Point<Pixels>], is_closed: bool, color: Hsla, window: &mut Window) {
    if corners.len() < 2 {
        return;
    }
    builder.add_polygon(corners, is_closed);
    match builder.build() {
        Ok(path) => window.paint_path(path, color),
        Err(error) => tracing::debug!(%error, "a part of a graph could not be built"),
    }
}
