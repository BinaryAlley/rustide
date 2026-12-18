//! Integration tests for [`Theme`].

use rustide_theme::{LogicalPixels, Theme, ThemeColor};

#[test]
fn dark_when_called_should_return_the_same_theme_every_time() {
    // Act
    let first = Theme::dark();
    let second = Theme::dark();

    // Assert
    assert_eq!(first, second);
    assert!(first.fonts.user_interface_size > LogicalPixels::new(0.0));
    assert_ne!(first.fonts.user_interface_family, "");
}

/// Covers THEMEDARK-103 and THEMEDARK-104: a toolbar button under the pointer and with its list open.
#[test]
fn dark_when_called_should_color_toolbar_buttons_under_the_pointer_and_with_their_list_open() {
    // Act
    let theme = Theme::dark();

    // Assert
    let colors = &theme.colors;
    assert_eq!(colors.highlight_fill, ThemeColor::rgb(0x3D, 0x3D, 0x3D), "THEMEDARK-103: the hover fill");
    assert_eq!(colors.highlight_border, ThemeColor::rgb(0x70, 0x70, 0x70), "THEMEDARK-103 and THEMEDARK-104: the border");
    assert_eq!(colors.toolbar_split_button_divider, ThemeColor::rgb(0x66, 0x66, 0x66), "THEMEDARK-103: the divider between a split button's parts");
    assert_eq!(colors.menu_fill, ThemeColor::rgb(0x2E, 0x2E, 0x2E), "THEMEDARK-104: the open drop-down fill");
}

/// Covers THEMEDARK-105: the tooltip is a light box with dark text.
#[test]
fn dark_when_called_should_color_tooltips_light_with_dark_text() {
    // Act
    let theme = Theme::dark();

    // Assert
    let colors = &theme.colors;
    assert_eq!(colors.tooltip_fill, ThemeColor::rgb(0xF1, 0xF2, 0xF7));
    assert_eq!(colors.tooltip_border, ThemeColor::rgb(0x76, 0x76, 0x76));
    assert_eq!(colors.tooltip_text, ThemeColor::rgb(0x57, 0x57, 0x57));
    assert!(colors.tooltip_fill.brightness() > colors.tooltip_border.brightness());
    assert!(colors.tooltip_border.brightness() > colors.tooltip_text.brightness());
}
