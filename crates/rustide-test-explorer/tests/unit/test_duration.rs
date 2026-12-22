//! Unit tests for [`duration_text`] and [`is_slow`].

use crate::test_duration::{duration_text, is_slow};

/// Covers TESTEXP-022: the form goes by the size, and nothing is rounded up.
#[test]
fn duration_text_when_the_duration_grows_should_go_from_milliseconds_to_minutes() {
    // Arrange
    let cases = [
        (0, "< 1 ms"),
        (999, "< 1 ms"),
        (1_000, "1 ms"),
        (737_400, "737 ms"),
        (999_999, "999 ms"),
        (1_000_000, "1.0 sec"),
        (4_790_000, "4.7 sec"),
        (46_800_000, "46.8 sec"),
        (59_999_999, "59.9 sec"),
        (60_000_000, "1.0 min"),
        (378_000_000, "6.3 min"),
        (7_200_000_000, "120.0 min"),
    ];

    for (microseconds, expected) in cases {
        // Act
        let text = duration_text(microseconds);

        // Assert
        assert_eq!(text, expected, "{microseconds} microseconds");
    }
}

/// Covers TESTEXP-022: a test of at least one second is slow.
#[test]
fn is_slow_when_a_test_takes_a_second_or_more_should_say_so() {
    // Arrange
    let cases = [(0, false), (999_999, false), (1_000_000, true), (u64::MAX, true)];

    for (microseconds, expected) in cases {
        // Act
        let slow = is_slow(microseconds);

        // Assert
        assert_eq!(slow, expected, "{microseconds} microseconds");
    }
}
