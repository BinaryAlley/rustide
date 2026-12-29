//! Painting the ruler and the graphs. All of it costs as much as they are wide, however long the session is (DIAGTOOLS-110).

use gpui::{BorderStyle, Bounds, ContentMask, PathBuilder, Pixels, Point, Window, fill, outline, point, px, size};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{GraphPoint, SessionTime, TimeLinePainter, ValueSeries, paint_dot, paint_shape, to_color};

use crate::{diagnostic_tools::DiagnosticTools, graph_kind::GraphKind, graph_pointer::GraphPointer};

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
    /// Paints the ruler, and returns its labels for [`paint_labels`](rustide_user_interface::paint_labels), each with where it begins (DIAGTOOLS-022, DIAGTOOLS-023).
    pub(crate) fn paint_ruler(&self, window: &mut Window) -> Vec<(Pixels, String)> {
        let labels = self.line().paint_ruler(window);
        self.paint_covers(window);
        labels
    }

    /// Paints `graph` with the grid behind it, and what belongs to `pointer` when that is over it.
    pub(crate) fn paint_graph(&self, graph: GraphKind, pointer: Option<GraphPointer>, window: &mut Window) {
        let pointer = pointer.filter(|over| over.graph == graph);
        window.with_content_mask(Some(ContentMask { bounds: self.bounds }), |masked| {
            self.line().paint_grid(masked);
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

    /// Returns what paints at the times of the session.
    const fn line(&self) -> TimeLinePainter<'_> {
        TimeLinePainter { view: self.tools.view(), theme: self.theme, bounds: self.bounds }
    }

    /// Paints the area of a graph, the grid over it, the line on it, and a dot at each value when they are far apart (DIAGTOOLS-041, DIAGTOOLS-046).
    fn paint_values(&self, values: &ValueSeries, scale: f64, window: &mut Window) {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let view = self.tools.view();
        let has_dots = values.has_dots(view);
        for run in values.runs(view) {
            let corners: Vec<Point<Pixels>> =
                run.iter().map(|GraphPoint { x, value }| point(self.bounds.left() + Pixels::from(*x), self.line().y_of(*value, scale))).collect();
            let (Some(first), Some(last)) = (corners.first(), corners.last()) else { continue };
            let feet = [point(last.x, self.bounds.bottom()), point(first.x, self.bounds.bottom())];
            let area: Vec<Point<Pixels>> = corners.iter().copied().chain(feet).collect();
            paint_shape(PathBuilder::fill(), &area, true, to_color(colors.diagnostic_area), window);
            for time in self.line().grid_times().filter(|time| (first.x..=last.x).contains(&self.line().x_of(*time))) {
                if let Some(value) = values.value_at(time) {
                    self.line().upright_line(
                        self.line().x_of(time),
                        self.line().y_of(value, scale),
                        self.bounds.bottom(),
                        to_color(colors.diagnostic_grid_over_area),
                        window,
                    );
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
            let (x, top) = (self.line().x_of(mark.time), self.bounds.top());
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
            let left = self.line().x_of(stretch.span.start());
            // One pixel stays free before the next bar, and a stretch without a length can still be seen.
            let width = (self.line().x_of(stretch.span.end()) - left - LINE).max(LINE);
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
        let inside = |time: SessionTime| self.line().x_of(time).clamp(self.bounds.left(), self.bounds.right());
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
        self.line().upright_line(x, self.bounds.top(), self.bounds.bottom(), to_color(self.theme.colors.diagnostic_pointer_line), window);
        if let Some(value) = pointer.value(self.tools) {
            let place = point(x, self.line().y_of(value, self.tools.scale(pointer.graph)));
            paint_dot(place, self.theme.metrics.diagnostic_pointer_dot, to_color(self.theme.colors.diagnostic_graph), window);
        }
    }
}

/// Returns a size of the theme in pixels.
const fn to_height(length: LogicalPixels) -> Pixels {
    px(length.get())
}
