//! Unit tests for [`ScrollBarSizes`].

use rustide_theme::Theme;

use super::ScrollBarSizes;
use crate::ScrollExtent;

/// Covers SCROLLBAR-002: the thumb is between the arrows at both ends of the way, in a list as beside a text.
#[test]
fn thumb_when_scrolled_should_stay_between_the_arrows() {
    // Arrange
    let metrics = Theme::dark().metrics;
    for sizes in [ScrollBarSizes::of_lists(&metrics), ScrollBarSizes::of_texts(&metrics)] {
        let track = sizes.track(300.0);

        // Act
        let [first, last] = [0.0, 1.0].map(|position| sizes.thumb(ScrollExtent { position, visible_share: 0.001 }, track));

        // Assert
        assert!((track.start - sizes.arrow_room()).abs() < f32::EPSILON && (track.end() - (300.0 - sizes.arrow_room())).abs() < 0.01, "{track:?}");
        assert!(first.start.abs() < f32::EPSILON && (last.start + last.length - track.length).abs() < 0.01, "{first:?} {last:?}");
        assert!(first.length >= sizes.minimum_thumb, "it can still be grabbed: {first:?}");
        assert!(sizes.arrow_breadth <= sizes.width && sizes.arrow_length < sizes.arrow_room(), "the arrows have room: {sizes:?}");
    }
}

/// Covers SCROLLBAR-003: in a bar that is too short for its arrows there is no thumb.
#[test]
fn thumb_when_the_bar_is_too_short_should_have_no_length() {
    // Arrange
    let sizes = ScrollBarSizes::of_lists(&Theme::dark().metrics);

    // Act
    let thumb = sizes.thumb(ScrollExtent { position: 0.5, visible_share: 0.5 }, sizes.track(sizes.arrow_room()));

    // Assert
    assert!(thumb.length.abs() < f32::EPSILON, "{thumb:?}");
}
