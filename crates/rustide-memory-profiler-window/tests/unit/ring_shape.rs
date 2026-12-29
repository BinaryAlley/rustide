//! Unit tests for [`ring_corners`] and [`place_on_circle`].

use super::*;

/// Covers MEMPROF-071: a point in the middle of a part lies where the part does.
#[test]
fn place_on_circle_when_a_point_is_a_corner_should_return_its_share() {
    for (start, end) in [(0.0, 0.25), (0.5, 0.501), (0.75, 1.0)] {
        // Act
        let corners = ring_corners((50.0, 50.0), (10.0, 20.0), (start, end));

        // Assert
        let first = place_on_circle((50.0, 50.0), corners.first().copied().expect("there are corners"));
        let last = place_on_circle((50.0, 50.0), corners.last().copied().expect("there are corners"));
        let is_near = |found: f32, expected: f32| (found - expected).abs() < 0.001 || (found - expected).abs() > 0.999;
        assert!(is_near(first.0, start) && (first.1 - 20.0).abs() < 0.01, "{first:?}");
        assert!(is_near(last.0, start) && (last.1 - 10.0).abs() < 0.01, "{last:?}");
    }
}

#[test]
fn ring_corners_when_a_part_is_small_should_have_fewer_corners() {
    // Act
    let (small, whole) = (ring_corners((0.0, 0.0), (1.0, 2.0), (0.0, 0.002)), ring_corners((0.0, 0.0), (1.0, 2.0), (0.0, 1.0)));

    // Assert
    assert!(small.len() < whole.len() / 10, "{} and {}", small.len(), whole.len());
}
