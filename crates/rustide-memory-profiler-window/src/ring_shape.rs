//! The shape of a part of a ring.

use std::f32::consts::{FRAC_PI_2, TAU};

/// How many straight lines stand for a whole circle.
const CIRCLE_STEPS: u16 = 180;

/// Returns the corners of the part of a ring around `center` from the share `start` of the circle on up to `end`, a quarter of a turn before the right and on
/// clockwise. The ring is between the radii `inner` and `outer`.
pub(crate) fn ring_corners(center: (f32, f32), (inner, outer): (f32, f32), (start, end): (f32, f32)) -> Vec<(f32, f32)> {
    let corner = |share: f32, radius: f32| {
        let angle = share.mul_add(TAU, -FRAC_PI_2);
        (radius.mul_add(angle.cos(), center.0), radius.mul_add(angle.sin(), center.1))
    };
    // A small part needs few lines, and there can be thousands of them.
    let steps = (1..=CIRCLE_STEPS).find(|steps| f32::from(*steps) >= (end - start) * f32::from(CIRCLE_STEPS)).unwrap_or(CIRCLE_STEPS).max(2);
    let step = (end - start) / f32::from(steps);
    let shares = || (0..=steps).map(|place| step.mul_add(f32::from(place), start));
    shares().map(|share| corner(share, outer)).chain(shares().rev().map(|share| corner(share, inner))).collect()
}

/// Returns the share of a circle around `center` at which the point `place` lies, as [`ring_corners`] counts it, and how far it is from the center.
pub(crate) fn place_on_circle(center: (f32, f32), place: (f32, f32)) -> (f32, f32) {
    let (x, y) = (place.0 - center.0, place.1 - center.1);
    (((y.atan2(x) + FRAC_PI_2) / TAU).rem_euclid(1.0), x.hypot(y))
}

#[cfg(test)]
#[path = "../tests/unit/ring_shape.rs"]
mod tests;
