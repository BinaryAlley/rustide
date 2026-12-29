//! Painting the memory of a session over the time (MEMPROF-018, MEMPROF-021). It costs as much as the graph is wide, however long the session is
//! (MEMPROF-029).

use gpui::{Bounds, ContentMask, Hsla, PathBuilder, Pixels, Point, Window, fill, point, px, size};
use rustide_theme::Theme;
use rustide_user_interface::{GraphPoint, TimeLinePainter, TimeView, ValueSeries, paint_shape, to_color, to_pixels};

use crate::{memory_area::MemoryArea, memory_graph::MemoryGraph};

/// The thickness of a line.
const LINE: Pixels = px(1.0);

/// Paints parts of a graph.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GraphPainter<'paint> {
    /// The graph.
    pub(crate) graph: &'paint MemoryGraph,
    /// The theme.
    pub(crate) theme: &'paint Theme,
    /// Where it is painted.
    pub(crate) bounds: Bounds<Pixels>,
}

impl GraphPainter<'_> {
    /// Returns what paints lines over the times of `view`.
    const fn line<'line>(&'line self, view: &'line TimeView) -> TimeLinePainter<'line> {
        TimeLinePainter { view, theme: self.theme, bounds: self.bounds }
    }

    /// Paints the areas with the line over them, the line at the pointer and the one at the present.
    pub(crate) fn paint_graph(&self, window: &mut Window) {
        let (colors, view) = (&self.theme.colors, self.graph.view());
        window.with_content_mask(Some(ContentMask { bounds: self.bounds }), |masked| {
            self.line(view).paint_grid(masked);
            self.paint_areas(view, self.graph.scale(), masked);
            let mut upright = |time, color: Hsla| {
                let line = self.line(view);
                line.upright_line(line.x_of(time), self.bounds.top(), self.bounds.bottom(), color, masked);
            };
            if self.graph.is_running() {
                upright(self.graph.now(), to_color(colors.memory_profiler_sum));
            }
            if let Some(time) = self.graph.pointer() {
                upright(time, to_color(colors.diagnostic_pointer_line));
            }
        });
    }

    /// Paints the whole time in small.
    pub(crate) fn paint_strip(&self, window: &mut Window) {
        let strip = self.graph.strip();
        let highest = self.graph.timeline().highest(strip, self.graph.shows_unmanaged()).max(1.0);
        window.with_content_mask(Some(ContentMask { bounds: self.bounds }), |masked| self.paint_areas(strip, highest, masked));
    }

    /// Paints the shown areas of `view`, where `scale` bytes are as high as the bounds. The highest one goes first and is covered by those below it.
    fn paint_areas(&self, view: &TimeView, scale: f64, window: &mut Window) {
        let colors = &self.theme.colors;
        let is_shown = |area: MemoryArea| self.graph.shows_unmanaged() || area != MemoryArea::Unmanaged;
        let shown = || self.graph.timeline().tops().rev().filter(|(area, _)| is_shown(*area));
        for (area, series) in shown() {
            for corners in self.corners(series, view, scale) {
                let (Some(first), Some(last)) = (corners.first(), corners.last()) else { continue };
                let feet = [point(last.x, self.bounds.bottom()), point(first.x, self.bounds.bottom())];
                let filled: Vec<Point<Pixels>> = corners.iter().copied().chain(feet).collect();
                paint_shape(PathBuilder::fill(), &filled, true, to_color(area.color(colors)), window);
            }
        }
        if let Some((_, series)) = shown().next() {
            for corners in self.corners(series, view, scale) {
                paint_shape(PathBuilder::stroke(LINE), &corners, false, to_color(colors.memory_profiler_sum), window);
            }
        }
    }

    /// Returns the points of `series` in `view`, one list for each stretch without a gap.
    fn corners(&self, series: &ValueSeries, view: &TimeView, scale: f64) -> Vec<Vec<Point<Pixels>>> {
        let place = |drawn: GraphPoint| point(self.bounds.left() + Pixels::from(drawn.x), self.line(view).y_of(drawn.value, scale));
        series.runs(view).into_iter().map(|run| run.into_iter().map(place).collect()).collect()
    }

    /// Paints a mark for each collection, as wide as it took but at least one pixel.
    pub(crate) fn paint_collections(&self, window: &mut Window) {
        let view = self.graph.view();
        let color = to_color(self.theme.colors.memory_profiler_collection);
        for mark in self.graph.timeline().collections().drawn(view) {
            let left = self.line(view).x_of(mark.time);
            let width = Pixels::from(mark.took / view.milliseconds_per_pixel()).max(LINE).min((self.bounds.right() - left).max(LINE));
            window.paint_quad(fill(
                Bounds::new(point(left, self.bounds.top()), size(width, to_pixels(self.theme.metrics.memory_profiler_collection_height))),
                color,
            ));
        }
    }
}
