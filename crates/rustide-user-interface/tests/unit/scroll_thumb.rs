//! Unit tests for [`ScrollThumb`].

use crate::ScrollThumb;

#[test]
fn new_when_the_content_is_scrolled_to_its_ends_should_touch_the_ends_of_the_track() {
    for (position, expected) in [(0.0, (0.0, 25.0)), (1.0, (75.0, 100.0)), (0.5, (37.5, 62.5)), (7.0, (75.0, 100.0)), (-1.0, (0.0, 25.0))] {
        // Act
        let thumb = ScrollThumb::new(position, 0.25, 100.0, 8.0);

        // Assert
        assert_eq!((thumb.start, thumb.start + thumb.length), expected, "position: {position}");
    }
}

#[test]
fn new_when_the_track_is_short_or_the_content_long_should_stay_inside_and_be_seen() {
    for (track, expected) in [(-5.0, 0.0), (0.0, 0.0), (6.0, 6.0), (100.0, 16.0)] {
        // Act
        let thumb = ScrollThumb::new(1.0, 0.000_1, track, 16.0);

        // Assert
        assert_eq!(thumb.length, expected, "track: {track}");
        assert!(thumb.start >= 0.0 && thumb.start + thumb.length <= track.max(0.0), "track: {track}, thumb: {thumb:?}");
    }
}

#[test]
fn position_at_when_given_where_a_thumb_is_should_return_its_position() {
    // Arrange
    let track = 200.0;

    for position in [0.0, 0.25, 1.0] {
        let thumb = ScrollThumb::new(position, 0.1, track, 16.0);

        // Act
        let found = thumb.position_at(thumb.start, track);

        // Assert
        assert!((found - position).abs() < 0.001, "position: {position}, found: {found}");
    }
    let full = ScrollThumb::new(0.0, 1.0, track, 16.0);
    assert_eq!((full.position_at(50.0, track), full.position_at(-50.0, track)), (0.0, 0.0), "a thumb that fills the track cannot be moved");
}

#[test]
fn contains_when_asked_should_say_whether_the_point_is_on_the_thumb() {
    // Arrange
    let thumb = ScrollThumb { start: 10.0, length: 20.0 };

    // Act
    let found = [9.0, 10.0, 29.0, 31.0].map(|point| thumb.contains(point));

    // Assert
    assert_eq!(found, [false, true, true, false]);
}
