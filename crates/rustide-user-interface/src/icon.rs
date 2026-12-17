//! Icons.

use gpui::{Img, SharedString, Styled, Window, img, px};

/// The pixel sizes icons are exported at, smallest first.
const EXPORTED_SIZES: [u16; 5] = [16, 20, 24, 32, 48];

/// The size icons are drawn at, in logical pixels.
const ICON_SIZE: f32 = 16.0;

/// Returns the asset path of the icon `name` drawn for a display whose scale factor is `scale_factor`: the smallest
/// exported size that is at least as large as the icon in physical pixels, or the largest one.
pub fn icon_asset_path(name: &str, scale_factor: f32) -> String {
    let wanted = ICON_SIZE * scale_factor;
    let size = EXPORTED_SIZES.iter().copied().find(|size| f32::from(*size) >= wanted).unwrap_or(48);
    format!("icons/{size}/{name}.png")
}

/// Returns the icon `name`, 16 logical pixels square, at the resolution of `window`'s display.
pub fn icon(name: &str, window: &Window) -> Img {
    img(SharedString::from(icon_asset_path(name, window.scale_factor()))).size(px(ICON_SIZE)).flex_none()
}

#[cfg(test)]
#[path = "../tests/unit/icon.rs"]
mod tests;
