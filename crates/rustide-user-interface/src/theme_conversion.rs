//! Conversions from theme tokens to gpui values.

use gpui::{Hsla, Pixels, px, rgba};
use rustide_theme::{LogicalPixels, ThemeColor};

/// Returns `color` as a gpui color.
pub fn to_color(color: ThemeColor) -> Hsla {
    rgba(color.to_rgba()).into()
}

/// Returns `length` as gpui pixels.
pub fn to_pixels(length: LogicalPixels) -> Pixels {
    px(length.get())
}

#[cfg(test)]
#[path = "../tests/unit/theme_conversion.rs"]
mod tests;
