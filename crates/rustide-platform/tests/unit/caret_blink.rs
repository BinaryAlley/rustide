//! Unit tests for the caret blink time.

use std::time::Duration;

use super::{DEFAULT_CARET_BLINK_INTERVAL, interval_from_windows};

#[test]
fn interval_from_windows_when_given_each_kind_of_blink_time_should_follow_it() {
    // Act
    let intervals = [u32::MAX, 0, 400].map(interval_from_windows);

    // Assert
    assert_eq!(intervals, [None, Some(DEFAULT_CARET_BLINK_INTERVAL), Some(Duration::from_millis(400))], "EDITOR-093: off, unknown, set");
}
