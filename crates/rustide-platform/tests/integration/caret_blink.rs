//! Integration tests for [`rustide_platform::caret_blink_interval`].

use rustide_platform::caret_blink_interval;

#[test]
fn caret_blink_interval_when_called_should_give_a_time_or_say_blinking_is_off() {
    // Act
    let interval = caret_blink_interval();

    // Assert
    assert!(interval.is_none_or(|time| !time.is_zero()), "EDITOR-093: a blinking caret is shown for some time: {interval:?}");
}
