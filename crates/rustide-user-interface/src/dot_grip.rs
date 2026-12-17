//! Grip dot patterns: the dots in an active tool window's title bar (DOCK-002) and at the start of a toolbar
//! (MAINWIN-011).

use gpui::{App, Bounds, Hsla, IntoElement, Pixels, Styled as _, Window, canvas, fill, point, px, size};

/// Which way a dot grip runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotGripOrientation {
    /// Three rows of dots across the free space of a title bar.
    Horizontal,
    /// Three columns of dots down the side of a toolbar.
    Vertical,
}

/// The distance between dots along a row or column.
const DOT_PITCH: f32 = 4.0;

/// The distance between rows or columns.
const LANE_PITCH: f32 = 2.0;

/// Returns a grip of single-pixel dots in `color` that fills its bounds: three lanes 2 px apart, dots 4 px apart along
/// each lane, the middle lane offset by 2 px.
pub fn dot_grip(orientation: DotGripOrientation, color: Hsla) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| paint_dots(bounds, orientation, color, window)).size_full()
}

/// Paints the dots of a grip in `bounds`.
fn paint_dots(bounds: Bounds<Pixels>, orientation: DotGripOrientation, color: Hsla, window: &mut Window) {
    let (length, breadth) = match orientation {
        DotGripOrientation::Horizontal => (bounds.size.width, bounds.size.height),
        DotGripOrientation::Vertical => (bounds.size.height, bounds.size.width),
    };
    let first_lane = (f32::from(breadth) / 2.0 - LANE_PITCH).floor();
    for lane in 0_u8..3 {
        let across = first_lane + f32::from(lane) * LANE_PITCH;
        let mut along = if lane == 1 { LANE_PITCH } else { 0.0 };
        while along < f32::from(length) {
            let origin = match orientation {
                DotGripOrientation::Horizontal => point(bounds.origin.x + px(along), bounds.origin.y + px(across)),
                DotGripOrientation::Vertical => point(bounds.origin.x + px(across), bounds.origin.y + px(along)),
            };
            window.paint_quad(fill(Bounds::new(origin, size(px(1.0), px(1.0))), color));
            along += DOT_PITCH;
        }
    }
}
