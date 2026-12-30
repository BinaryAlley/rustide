//! Unit tests for [`FloatingDocumentPlace`].

use rustide_workspace::RememberedFloatingPlace;

use super::*;

/// Covers SOLSTATE-036: what is remembered of a place in whole pixels is that place again, with the monitor or without one, also left of the first monitor.
#[test]
fn from_remembered_when_a_place_was_remembered_should_be_that_place() {
    for monitor in [None, Some("second")] {
        // Arrange
        let bounds = FloatingBounds { x: -640.0, y: 25.0, width: 900.0, height: 700.0 };
        let place = FloatingDocumentPlace { bounds, monitor: monitor.map(MonitorId::new) };

        // Act
        let returned = FloatingDocumentPlace::from_remembered(&place.to_remembered());

        // Assert
        assert_eq!(returned, place, "{monitor:?}");
    }
}

/// Covers SOLSTATE-036: a fraction of a pixel is rounded, and a place that no screen has is kept within the limits.
#[test]
fn to_remembered_when_numbers_do_not_fit_should_take_the_nearest() {
    // Arrange
    let bounds = FloatingBounds { x: 10.4, y: f32::MAX, width: 900.6, height: 700.0 };

    // Act
    let remembered = FloatingDocumentPlace { bounds, monitor: None }.to_remembered();

    // Assert
    assert_eq!(remembered, RememberedFloatingPlace { x: 10, y: i16::MAX, width: 901, height: 700, monitor: None });
}
