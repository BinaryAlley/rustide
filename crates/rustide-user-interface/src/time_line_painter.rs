//! Painting what all graphs over the time of a session share: the ruler, upright lines, areas and dots. All of it costs as much as the graph is wide, however
//! long the session is (DIAGTOOLS-110).

use gpui::{App, BorderStyle, Bounds, ContentMask, Hsla, PathBuilder, Pixels, Point, SharedString, TextAlign, TextRun, Window, fill, point, px, quad, size};
use rustide_theme::{LogicalPixels, Theme};

use crate::{
    ruler_label::ruler_label,
    ruler_scale::{MarkSize, RulerScale},
    session_time::SessionTime,
    theme_conversion::to_color,
    time_view::TimeView,
};

/// How thick a line is.
const LINE: Pixels = px(1.0);

/// Paints lines at times of a session, into the ruler or a graph.
#[derive(Debug, Clone, Copy)]
pub struct TimeLinePainter<'paint> {
    /// The part of the session that is in view.
    pub view: &'paint TimeView,
    /// The colors and the sizes.
    pub theme: &'paint Theme,
    /// Where the ruler or the graph is, as wide as the view.
    pub bounds: Bounds<Pixels>,
}

impl TimeLinePainter<'_> {
    /// Paints the ruler, and returns its labels for [`paint_labels`], each with where it begins (DIAGTOOLS-022, DIAGTOOLS-023).
    pub fn paint_ruler(&self, window: &mut Window) -> Vec<(Pixels, String)> {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let scale = RulerScale::at(self.view.milliseconds_per_pixel());
        let mut labels = Vec::new();
        for mark in scale.marks(self.view) {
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
        labels
    }

    /// Returns where `time` is.
    pub fn x_of(&self, time: SessionTime) -> Pixels {
        self.bounds.left() + Pixels::from(self.view.x_of(time))
    }

    /// Returns how high `value` is drawn with `scale` as the largest value.
    pub fn y_of(&self, value: f64, scale: f64) -> Pixels {
        self.bounds.bottom() - Pixels::from(value / scale * f64::from(self.bounds.size.height))
    }

    /// Returns the times of the long lines of the ruler, which go on through the graphs.
    pub fn grid_times(&self) -> impl Iterator<Item = SessionTime> + use<> {
        let marks = RulerScale::at(self.view.milliseconds_per_pixel()).marks(self.view);
        marks.into_iter().filter(|mark| mark.size == MarkSize::Full).map(|mark| mark.time)
    }

    /// Paints the lines behind a graph.
    pub fn paint_grid(&self, window: &mut Window) {
        let color = to_color(self.theme.colors.diagnostic_grid);
        self.grid_times().for_each(|time| self.upright_line(self.x_of(time), self.bounds.top(), self.bounds.bottom(), color, window));
    }

    /// Paints a line one pixel wide from `top` to `bottom`, if it lies in the graph.
    pub fn upright_line(&self, x: Pixels, top: Pixels, bottom: Pixels, color: Hsla, window: &mut Window) {
        if x >= self.bounds.left() && x < self.bounds.right() {
            window.paint_quad(fill(Bounds::from_corners(point(x, top), point(x + LINE, bottom)), color));
        }
    }
}

/// Paints `labels` in `color`, each with the place where it begins, near the upper edge of `bounds` and not beyond it.
pub fn paint_labels(labels: Vec<(Pixels, String)>, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window, app: &mut App) {
    let style = window.text_style();
    let (font_size, line_height) = (style.font_size.to_pixels(window.rem_size()), window.line_height());
    window.with_content_mask(Some(ContentMask { bounds }), |masked| {
        for (x, text) in labels {
            let run = TextRun { len: text.len(), font: style.font(), color, background_color: None, underline: None, strikethrough: None };
            let line = masked.text_system().shape_line(SharedString::from(text), font_size, &[run], None);
            if let Err(error) = line.paint(point(x, bounds.top()), line_height, TextAlign::Left, None, masked, app) {
                tracing::debug!(%error, "a label of a graph could not be painted");
            }
        }
    });
}

/// Returns a size of the theme in pixels.
const fn to_height(length: LogicalPixels) -> Pixels {
    px(length.get())
}

/// Paints a round dot around `middle`.
pub fn paint_dot(middle: Point<Pixels>, diameter: LogicalPixels, color: Hsla, window: &mut Window) {
    let length = to_height(diameter);
    let bounds = Bounds::centered_at(middle, size(length, length));
    window.paint_quad(quad(bounds, length / 2.0, color, px(0.0), color, BorderStyle::Solid));
}

/// Paints the line or the area with `corners`, as the new path `builder` says. The line goes back to its beginning if `is_closed`.
pub fn paint_shape(mut builder: PathBuilder, corners: &[Point<Pixels>], is_closed: bool, color: Hsla, window: &mut Window) {
    if corners.len() < 2 {
        return;
    }
    builder.add_polygon(corners, is_closed);
    match builder.build() {
        Ok(path) => window.paint_path(path, color),
        Err(error) => tracing::debug!(%error, "a part of a graph could not be built"),
    }
}
