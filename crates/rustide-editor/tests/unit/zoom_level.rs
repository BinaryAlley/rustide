//! Unit tests for [`ZoomLevel`].

use crate::ZoomLevel;

#[test]
fn new_when_outside_the_limits_should_keep_the_zoom_inside() {
    // Arrange
    let cases = [(5, 20), (20, 20), (135, 135), (400, 400), (900, 400)];

    for (percent, expected) in cases {
        // Act
        let zoom = ZoomLevel::new(percent);

        // Assert
        assert_eq!(zoom.get(), expected, "percent: {percent}");
    }
}

#[test]
fn zoomed_in_and_zoomed_out_when_called_should_step_through_the_presets() {
    // Arrange
    let cases = [(100, 150, 70), (135, 150, 100), (20, 50, 20), (400, 400, 200)];

    for (percent, larger, smaller) in cases {
        // Act
        let zoom = ZoomLevel::new(percent);

        // Assert
        assert_eq!((zoom.zoomed_in().get(), zoom.zoomed_out().get()), (larger, smaller), "percent: {percent}");
    }
}

#[test]
fn factor_and_display_when_called_should_describe_the_zoom() {
    // Arrange
    let zoom = ZoomLevel::new(150);

    // Act
    let described = (zoom.factor(), zoom.to_string(), ZoomLevel::default());

    // Assert
    assert_eq!(described, (1.5, "150 %".to_owned(), ZoomLevel::NORMAL));
}
