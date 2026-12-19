//! Triangles drawn in a color of the theme, which icons cannot take.

use gpui::{Bounds, Canvas, Hsla, PathBuilder, Pixels, Point, canvas};

/// Returns an element that fills the triangle between the three points that `corners` returns for its bounds with `color`.
pub(crate) fn triangle(corners: impl FnOnce(Bounds<Pixels>) -> [Point<Pixels>; 3] + 'static, color: Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut builder = PathBuilder::fill();
            builder.add_polygon(&corners(bounds), true);
            match builder.build() {
                Ok(path) => window.paint_path(path, color),
                Err(error) => tracing::debug!(%error, "a triangle could not be built"),
            }
        },
    )
}
