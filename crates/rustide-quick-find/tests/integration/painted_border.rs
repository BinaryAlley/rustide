//! Finding a border in what a window paints.

use gpui::{Bounds, Edges, Hsla, Quad, ScaledPixels};

/// Returns whether a border in `color` goes around all four sides of `bounds`, whose edges may lie up to `tolerance` away.
///
/// gpui paints a border as one strip for each side, all with the bounds of the whole border and each with a content mask of its own. With square corners the
/// strips are filled with the color of the border and have no widths.
pub(crate) fn has_border_around(quads: &[Quad], bounds: &Bounds<ScaledPixels>, color: Hsla, tolerance: f32) -> bool {
    let is_near = |one: ScaledPixels, other: ScaledPixels| (one.as_f32() - other.as_f32()).abs() <= tolerance;
    let is_long = |length: ScaledPixels, whole: ScaledPixels| length.as_f32() >= whole.as_f32() - 2.0 * tolerance;
    let mut sides = Edges::all(false);
    for quad in quads.iter().filter(|quad| quad.border_color == color) {
        let is_around = is_near(quad.bounds.left(), bounds.left())
            && is_near(quad.bounds.right(), bounds.right())
            && is_near(quad.bounds.top(), bounds.top())
            && is_near(quad.bounds.bottom(), bounds.bottom());
        let is_strip = quad.border_widths == Edges::default() && quad.background.as_solid() == Some(color);
        let strip = quad.bounds.intersect(&quad.content_mask.bounds);
        let is_wide = is_long(strip.size.width, bounds.size.width);
        let is_high = is_long(strip.size.height, bounds.size.height);
        let has_side = |width: ScaledPixels| is_around && (is_strip || width.as_f32() > 0.0);
        sides.top |= has_side(quad.border_widths.top) && is_wide && is_near(strip.top(), bounds.top());
        sides.right |= has_side(quad.border_widths.right) && is_high && is_near(strip.right(), bounds.right());
        sides.bottom |= has_side(quad.border_widths.bottom) && is_wide && is_near(strip.bottom(), bounds.bottom());
        sides.left |= has_side(quad.border_widths.left) && is_high && is_near(strip.left(), bounds.left());
    }
    sides == Edges::all(true)
}
