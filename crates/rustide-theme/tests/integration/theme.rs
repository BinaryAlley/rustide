//! Integration tests for [`Theme`].

use rustide_theme::{LogicalPixels, Theme};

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
