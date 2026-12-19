//! Triangles and other polygons drawn in a color of the theme, which icons cannot take.

use gpui::{Bounds, Canvas, Hsla, PathBuilder, Pixels, Point, Window, canvas};

/// Returns an element that fills the triangle between the three points that `corners` returns for its bounds with `color`.
pub(crate) fn triangle(corners: impl FnOnce(Bounds<Pixels>) -> [Point<Pixels>; 3] + 'static, color: Hsla) -> Canvas<()> {
    canvas(|_, _, _| (), move |bounds, (), window, _| paint_polygon(PathBuilder::fill(), &corners(bounds), color, window))
}

/// Paints the polygon with the corners `points` in `color`. The new path `builder` says whether it is filled or drawn as a line.
pub(crate) fn paint_polygon(mut builder: PathBuilder, points: &[Point<Pixels>], color: Hsla, window: &mut Window) {
    builder.add_polygon(points, true);
    match builder.build() {
        Ok(path) => window.paint_path(path, color),
        Err(error) => tracing::debug!(%error, "a polygon could not be built"),
    }
}
