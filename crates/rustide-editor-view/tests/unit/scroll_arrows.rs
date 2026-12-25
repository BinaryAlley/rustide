//! Unit tests for the track between the arrows of a scroll bar.

use super::VerticalArrows;

/// Covers EDITOR-036 and SPLIT-009: the track is what the arrows leave of the bar, which without an up arrow begins at the top.
#[test]
fn track_when_the_bar_is_high_enough_should_be_between_the_arrows() {
    // Arrange
    let both = VerticalArrows { room: 17.0, has_up: true };
    let only_down = VerticalArrows { room: 17.0, has_up: false };

    // Act
    let (between, from_the_top) = (both.track(200.0), only_down.track(200.0));

    // Assert
    assert!((between.start - 17.0).abs() < 0.01 && (between.length - 166.0).abs() < 0.01, "{between:?}");
    assert!(from_the_top.start.abs() < 0.01 && (from_the_top.length - 183.0).abs() < 0.01, "{from_the_top:?}");
}

/// Covers EDITOR-036: in a bar too low for the arrows each has half of it, and nothing is left for the thumb.
#[test]
fn track_when_the_bar_is_too_low_should_have_no_length() {
    for height in [34.0, 20.0, 5.0, 0.0] {
        // Arrange
        let arrows = VerticalArrows { room: 17.0, has_up: true };

        // Act
        let track = arrows.track(height);

        // Assert
        assert!((track.start - height / 2.0).abs() < 0.01 && track.length.abs() < 0.01, "{height}: {track:?}");
    }
}
