//! Unit tests for [`UsageCalculator`].

use std::{num::NonZeroU32, time::Duration};

use rustide_platform::ProcessUsage;

use crate::{session_clock::SessionMoment, usage_calculator::UsageCalculator};

/// The shortest stretch of the calculators of these tests.
const SHORTEST: Duration = Duration::from_millis(100);

/// Returns a calculator for a computer with four processors.
fn calculator() -> UsageCalculator {
    UsageCalculator::new(NonZeroU32::new(4).expect("four is not zero"), SHORTEST)
}

/// Returns the session time `milliseconds`, at which the program runs.
fn running(milliseconds: u64) -> SessionMoment {
    SessionMoment { session_time: Duration::from_millis(milliseconds), is_running: true }
}

/// Returns the session time `milliseconds`, at which the program is paused.
fn paused(milliseconds: u64) -> SessionMoment {
    SessionMoment { is_running: false, ..running(milliseconds) }
}

/// Returns the use of 500 bytes and of `milliseconds` of processor time.
fn used(milliseconds: u64) -> ProcessUsage {
    ProcessUsage { private_bytes: 500, processor_time: Duration::from_millis(milliseconds) }
}

/// Covers DIAGTOOLS-045: one busy thread of four processors is a quarter.
#[test]
fn take_when_one_thread_was_busy_should_return_the_share_of_all_processors() {
    // Arrange
    let mut calculator = calculator();
    let first = calculator.take(running(1_000), used(50));

    // Act
    let measurement = calculator.take(running(1_200), used(250)).expect("the stretch is long enough");

    // Assert
    assert_eq!(first, None);
    assert_eq!(measurement.time, Duration::from_millis(1_200));
    assert_eq!(measurement.private_bytes, 500);
    assert!((measurement.processor_share.percent() - 25.0).abs() < 0.001, "{measurement:?}");
}

#[test]
fn take_when_the_stretch_is_too_short_should_count_it_to_the_next_one() {
    // Arrange
    let mut calculator = calculator();
    calculator.take(running(0), used(0));

    // Act
    let short = calculator.take(running(50), used(200));
    let long = calculator.take(running(200), used(200)).expect("the stretch is long enough");

    // Assert
    assert_eq!(short, None);
    assert!((long.processor_share.percent() - 25.0).abs() < 0.001, "{long:?}");
}

/// Covers DIAGTOOLS-113: the last value is that of the pause, and the work in a pause is in no value.
#[test]
fn take_when_the_program_works_in_a_pause_should_leave_that_out() {
    // Arrange
    let mut calculator = calculator();
    calculator.take(running(0), used(0));

    // Act
    let at_the_pause = calculator.take(paused(200), used(0));
    let in_the_pause = calculator.take(paused(200), used(5_000));
    let resumed = calculator.take(running(200), used(9_000));
    let later = calculator.take(running(400), used(9_200)).expect("the stretch is long enough");

    // Assert
    assert_eq!(at_the_pause.map(|measurement| measurement.time), Some(Duration::from_millis(200)));
    assert_eq!([in_the_pause, resumed], [None, None]);
    assert!((later.processor_share.percent() - 25.0).abs() < 0.001, "{later:?}");
}

#[test]
fn take_when_the_numbers_contradict_each_other_should_stay_between_nothing_and_everything() {
    // Arrange
    let cases = [("more work than there is time", 900_000, 100.0), ("a time that goes back", 10, 0.0)];

    for (case, processor_time, expected) in cases {
        let mut calculator = calculator();
        calculator.take(running(0), used(500));

        // Act
        let measurement = calculator.take(running(200), used(processor_time)).expect("the stretch is long enough");

        // Assert
        assert!((measurement.processor_share.percent() - expected).abs() < 0.001, "case: {case}, {measurement:?}");
    }
}
