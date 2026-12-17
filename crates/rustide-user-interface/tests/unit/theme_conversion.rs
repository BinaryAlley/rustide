//! Unit tests for the conversions from theme tokens to gpui values.

use gpui::px;
use rustide_theme::{LogicalPixels, ThemeColor};

use crate::{to_color, to_pixels};

#[test]
fn to_color_when_colors_differ_in_brightness_should_keep_their_order() {
    // Arrange
    let dark = ThemeColor::rgb(0x1F, 0x1F, 0x1F);
    let light = ThemeColor::rgb(0xFA, 0xFA, 0xFA);

    // Act
    let (dark_color, light_color) = (to_color(dark), to_color(light));

    // Assert
    assert!(dark_color.l < light_color.l);
    assert!((dark_color.a - 1.0).abs() < f32::EPSILON);
}

#[test]
fn to_pixels_when_called_should_keep_the_length() {
    // Act
    let pixels = to_pixels(LogicalPixels::new(19.0));

    // Assert
    assert_eq!(pixels, px(19.0));
}
