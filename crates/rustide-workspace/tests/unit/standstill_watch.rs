//! Unit tests for [`StandstillWatch`] (specs/debugger/running-and-stepping.md, DEBUGRUN-130).

use std::time::Duration;

use crate::standstill_watch::{STANDSTILL_ANSWER_COUNT, StandstillWatch};

/// Returns a watch that looks at a program which was let run after a Break All.
fn looking() -> StandstillWatch {
    let mut watch = StandstillWatch::default();
    watch.suspect();
    watch.begin();
    watch
}

/// Takes one answer for the present look of `watch` after `processor_time` was used.
fn answer(watch: &mut StandstillWatch, processor_time: Duration) {
    watch.take_processor_time(processor_time);
    if let Some(number) = watch.number() {
        watch.take_calls(number);
    }
}

/// Covers DEBUGRUN-130: a look begins only for a program that is suspected, and once.
#[test]
fn begin_when_called_should_begin_one_look_for_a_suspected_program() {
    // Arrange
    let mut watch = StandstillWatch::default();

    // Act
    let unsuspected = (watch.begin(), watch.number());
    watch.suspect();
    let suspected = [watch.begin(), watch.begin()];

    // Assert
    assert_eq!((unsuspected, suspected), ((false, None), [true, false]));
    assert!(watch.number().is_some());
}

/// Covers DEBUGRUN-130: the suspicion stays when a look ends, and goes when the program was seen to run.
#[test]
fn begin_when_a_look_has_ended_should_depend_on_what_was_seen() {
    // Arrange
    let mut ended = looking();
    let mut refused = looking();
    let number = refused.number().expect("somebody looks");

    // Act
    ended.end();
    refused.take_refusal(number);

    // Assert
    assert_eq!((ended.begin(), refused.begin()), (true, false));
}

/// Covers DEBUGRUN-130: the program stands still once enough answers have come and it has used no processor time since the first was asked for.
#[test]
fn take_processor_time_when_enough_answers_have_come_should_find_the_standstill() {
    // Arrange
    let used = Duration::from_millis(300);
    let mut idle = looking();
    let mut busy = looking();

    // Act
    for _ in 0..STANDSTILL_ANSWER_COUNT {
        answer(&mut idle, used);
        answer(&mut busy, used);
    }
    let before = idle.is_standing_still();
    idle.take_processor_time(used);
    busy.take_processor_time(used.saturating_add(Duration::from_millis(1)));

    // Assert
    assert_eq!((before, idle.is_standing_still(), busy.is_standing_still()), (false, true, false));
}

/// Covers DEBUGRUN-130: a report of the debugger, and processor time that was used after all, show a program that was found to stand still to run.
#[test]
fn take_report_when_the_program_stands_still_should_begin_anew() {
    for is_report in [true, false] {
        // Arrange
        let used = Duration::from_millis(300);
        let mut watch = looking();
        for _ in 0..=STANDSTILL_ANSWER_COUNT {
            answer(&mut watch, used);
        }
        let was_standing_still = watch.is_standing_still();

        // Act
        if is_report {
            watch.take_report();
        } else {
            watch.take_processor_time(used.saturating_add(Duration::from_secs(1)));
        }

        // Assert
        assert_eq!((was_standing_still, watch.is_standing_still()), (true, false), "is a report: {is_report}");
        assert!(watch.number().is_some(), "somebody goes on looking");
    }
}

/// Covers DEBUGRUN-130: what comes for an earlier look, or when nobody looks, changes nothing.
#[test]
fn take_calls_when_they_are_for_an_earlier_look_should_change_nothing() {
    // Arrange
    let mut watch = looking();
    let earlier = watch.number().expect("somebody looks");
    watch.end();

    // Act
    let without_a_look = watch.take_calls(earlier);
    watch.take_processor_time(Duration::ZERO);
    watch.take_report();
    watch.begin();
    let later = watch.take_calls(earlier);
    watch.take_refusal(earlier);

    // Assert
    assert_eq!((without_a_look, later), (false, false));
    assert!(watch.number().is_some_and(|number| number != earlier), "the present look goes on: {watch:?}");
}
