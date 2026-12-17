//! Unit tests for [`ThemeColor`].

use crate::ThemeColor;

#[test]
fn rgb_when_called_should_pack_the_channels_with_full_alpha() {
    // Act
    let color = ThemeColor::rgb(0x71, 0x60, 0xE8);

    // Assert
    assert_eq!(color.to_rgba(), 0x7160_E8FF);
}

#[test]
fn brightness_when_colors_differ_should_order_them_from_dark_to_light() {
    // Arrange
    let colors = [ThemeColor::rgb(0, 0, 0), ThemeColor::rgb(0x1F, 0x1F, 0x1F), ThemeColor::rgb(0x70, 0x70, 0x70), ThemeColor::rgb(0xFF, 0xFF, 0xFF)];

    // Act
    let brightness: Vec<u32> = colors.iter().map(|color| color.brightness()).collect();

    // Assert
    assert!(brightness.windows(2).all(|pair| pair.first() < pair.get(1)));
    assert_eq!(brightness.last(), Some(&255));
}

#[test]
fn rgba_when_called_should_pack_the_alpha_last() {
    // Act
    let color = ThemeColor::rgba(0x71, 0x60, 0xE8, 0x60);

    // Assert
    assert_eq!(color.to_rgba(), 0x7160_E860);
    assert_eq!(color.brightness(), ThemeColor::rgb(0x71, 0x60, 0xE8).brightness());
}
