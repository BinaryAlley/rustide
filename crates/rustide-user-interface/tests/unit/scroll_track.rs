//! Unit tests for [`ScrollTrack`].

use super::ScrollTrack;

/// Covers SCROLLBAR-002 and SCROLLBAR-003: the track is what the arrows leave, and there is none in a bar that is too short for them.
#[test]
fn between_when_called_should_be_what_the_arrows_leave() {
    let cases = [
        ((17.0, 17.0, 100.0), (17.0, 66.0)),
        ((0.0, 17.0, 100.0), (0.0, 83.0)),
        ((17.0, 17.0, 20.0), (10.0, 0.0)),
        ((17.0, 17.0, 0.0), (0.0, 0.0)),
        ((17.0, 17.0, -5.0), (0.0, 0.0)),
    ];
    for ((first, last, length), (start, track_length)) in cases {
        // Act
        let track = ScrollTrack::between(first, last, length);

        // Assert
        assert_eq!(track, ScrollTrack { start, length: track_length }, "{first} and {last} in {length}");
        assert!(track.end() <= length.max(0.0), "{track:?} in {length}");
    }
}
