//! Unit tests for [`ZoomLevel`].

use crate::{ZoomLevel, ZoomLevelError};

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

#[test]
fn parse_when_given_typed_text_should_accept_whole_percents_from_20_to_400_only() {
    // Act
    let accepted = ["150", "150%", " 150 % ", "20", "400%"].map(ZoomLevel::parse);
    let refused = ["19", "401", "15.5", "abc", "", "%", "-50", "+50", "1 50"].map(ZoomLevel::parse);

    // Assert
    assert_eq!(accepted.map(|zoom| zoom.map(ZoomLevel::get)), [Some(150), Some(150), Some(150), Some(20), Some(400)], "EDITOR-042");
    assert_eq!(refused, [None; 9], "EDITOR-042: out of range or not a whole number");
}

/// Covers EDITOR-141: a number that was kept is a zoom when it is within the limits, and none when it is outside.
#[test]
fn try_from_when_given_a_number_should_accept_20_to_400_only() {
    for percent in [20, 135, 400] {
        // Act
        let zoom = ZoomLevel::try_from(percent);

        // Assert
        assert_eq!(zoom.map(u16::from), Ok(percent), "percent: {percent}");
    }
    for percent in [0, 19, 401, u16::MAX] {
        // Act
        let refused = ZoomLevel::try_from(percent);

        // Assert
        assert_eq!(refused, Err(ZoomLevelError { percent, smallest: 20, largest: 400 }), "percent: {percent}");
    }
}

#[test]
fn stepped_when_near_the_limits_should_keep_the_zoom_inside() {
    // Act
    let steps = [(155, 10), (155, -10), (395, 10), (25, -10), (400, 10)].map(|(percent, points)| ZoomLevel::new(percent).stepped(points).get());

    // Assert
    assert_eq!(steps, [165, 145, 400, 20, 400], "EDITOR-044");
}
