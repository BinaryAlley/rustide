//! Unit tests for [`StoredPlace`].

use serde_json::json;

use crate::{FloatingBounds, MonitorId, stored_place::StoredPlace};

/// A place with fractions.
const PLACE: FloatingBounds = FloatingBounds { x: 300.4, y: -20.6, width: 538.0, height: 0.2 };

/// Covers ADR 0008, point 5: whole logical pixels with the monitor, and only a size where nobody knows places. What is kept is never too small to be used
/// again.
#[test]
fn new_when_more_or_less_is_known_should_keep_that_in_whole_pixels() {
    // Arrange
    let monitor = MonitorId::new("second");
    let cases = [
        ("everything", Some(&monitor), true, json!({ "x": 300, "y": -21, "width": 538, "height": 1, "monitor": "second" })),
        ("the monitor was known before", Some(&monitor), false, json!({ "x": 300, "y": -21, "width": 538, "height": 1, "monitor": "second" })),
        ("only the place", None, true, json!({ "x": 300, "y": -21, "width": 538, "height": 1 })),
        ("only the size", None, false, json!({ "width": 538, "height": 1 })),
    ];

    for (case, on_monitor, can_choose_places, expected) in cases {
        // Act
        let stored = StoredPlace::new(PLACE, on_monitor, can_choose_places);

        // Assert
        assert_eq!(serde_json::to_value(&stored).ok(), Some(expected), "case: {case}");
        assert_eq!(stored.monitor().as_ref(), on_monitor, "case: {case}");
    }
}

#[test]
fn corner_when_one_edge_is_missing_should_give_none() {
    // Arrange
    let place = |value| serde_json::from_value::<StoredPlace>(value).expect("the size is there");
    let cases = [
        (place(json!({ "x": 1.4, "y": 2, "width": 3, "height": 4 })), Some((1.0, 2.0))),
        (place(json!({ "x": 1, "width": 3, "height": 4 })), None),
        (place(json!({ "width": 3, "height": 4 })), None),
    ];

    for (stored, expected) in cases {
        // Act
        let corner = stored.corner();

        // Assert
        assert_eq!(corner, expected, "{stored:?}");
    }
}

/// Covers DOCK-052: a window without a width or a height cannot be.
#[test]
fn deserialize_when_a_length_is_not_above_zero_should_fail() {
    // Arrange
    let cases = [(3.0, Some((3.0, 4.0))), (0.2, Some((1.0, 4.0))), (0.0, None), (-3.0, None)];

    for (width, expected) in cases {
        // Act
        let stored = serde_json::from_value::<StoredPlace>(json!({ "width": width, "height": 4 }));

        // Assert
        assert_eq!(stored.ok().map(|place| place.size()), expected, "{width}");
    }
}
