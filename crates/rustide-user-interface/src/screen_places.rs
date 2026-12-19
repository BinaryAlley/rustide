//! Places in a window and on the screen, on monitors with different scaling (DOCK-055).

use gpui::{Bounds, DevicePixels, Pixels, Point, Size, point};

/// Returns where `pointer` is in a window whose content begins at `content_origin`, both in physical pixels of the screen. `scale_factor` is that of this
/// window, whatever window the pointer drags.
pub(crate) fn position_in_window(pointer: (i32, i32), content_origin: (i32, i32), scale_factor: f32) -> Point<Pixels> {
    let from_the_corner = point(DevicePixels(pointer.0 - content_origin.0), DevicePixels(pointer.1 - content_origin.1));
    Bounds::new(from_the_corner, Size::default()).to_pixels(scale_factor).origin
}

/// Returns which physical pixels of the screen `area` covers, which is in a window whose content begins at `content_origin` and has the scale factor
/// `scale_factor`.
pub(crate) fn rectangle_on_screen(area: Bounds<Pixels>, content_origin: (i32, i32), scale_factor: f32) -> Bounds<DevicePixels> {
    area.to_device_pixels(scale_factor) + point(DevicePixels(content_origin.0), DevicePixels(content_origin.1))
}

#[cfg(test)]
#[path = "../tests/unit/screen_places.rs"]
mod tests;
