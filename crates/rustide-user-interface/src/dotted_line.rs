//! Dotted lines: [`dots`] and [`dotted_outline`].

use std::iter::successors;

use gpui::{App, Bounds, Canvas, Hsla, Pixels, Styled as _, Window, canvas, fill, point, px, size};

/// Returns the dots of a dotted `line`: squares as wide as the line, with gaps of the same size between them.
pub(crate) fn dots(line: Bounds<Pixels>) -> impl Iterator<Item = Bounds<Pixels>> {
    let side = line.size.width.min(line.size.height);
    let step = if line.size.width > line.size.height { point(side * 2.0, px(0.0)) } else { point(px(0.0), side * 2.0) };
    let first = Bounds::new(line.origin, size(side, side));
    successors(Some(first), move |dot| Some(*dot + step)).take_while(move |dot| line.contains(&dot.origin))
}

/// Returns a dotted outline in `color` inside the edges of what it is put into, with dots of 1 px. It says that this has the keyboard focus.
pub(crate) fn dotted_outline(color: Hsla) -> Canvas<()> {
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let dot = px(1.0);
        let (wide, tall) = (size(bounds.size.width, dot), size(dot, bounds.size.height));
        let edges = [
            Bounds::new(bounds.origin, wide),
            Bounds::new(point(bounds.left(), bounds.bottom() - dot), wide),
            Bounds::new(bounds.origin, tall),
            Bounds::new(point(bounds.right() - dot, bounds.top()), tall),
        ];
        for place in edges.into_iter().flat_map(dots) {
            window.paint_quad(fill(place, color));
        }
    };
    canvas(|_, _, _| (), paint).absolute().size_full()
}
