//! Unit tests for [`SessionClock`].

use std::{
    thread,
    time::{Duration, Instant},
};

use crate::SessionClock;

/// Covers DIAGTOOLS-020.
#[test]
fn session_time_when_the_program_runs_should_go_on() {
    // Arrange
    let clock = SessionClock::start();
    let before = clock.session_time();

    // Act
    let mut after = before;
    while after <= before {
        after = clock.session_time();
    }

    // Assert
    assert!(clock.is_running());
    assert!(after > before);
}

/// Covers DIAGTOOLS-048.
#[test]
fn pause_when_called_should_let_the_session_time_stand_still_until_resume() {
    // Arrange
    let clock = SessionClock::start();

    // Act
    let at_the_pause = clock.pause();
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_millis(20) {
        thread::yield_now();
    }
    let in_the_pause = clock.session_time();
    let was_running = clock.is_running();
    let at_the_end = clock.resume();

    // Assert
    assert!(!was_running);
    assert_eq!(in_the_pause, at_the_pause);
    assert_eq!(at_the_end, at_the_pause);
    assert!(clock.is_running());
}

#[test]
fn pause_when_paused_already_should_change_nothing() {
    // Arrange
    let clock = SessionClock::start();
    let first = clock.pause();

    // Act
    let second = clock.pause();

    // Assert
    assert_eq!(second, first);
    assert!(!clock.is_running());
}

#[test]
fn moment_at_when_the_instant_lies_before_a_pause_should_return_the_time_it_had_then() {
    // Arrange
    let clock = SessionClock::start();
    let while_running = Instant::now();
    let before = clock.moment_at(while_running).session_time;
    let at_the_pause = clock.pause();
    let in_the_pause = Instant::now();
    let at_the_end = clock.resume();

    // Act
    let moments = [while_running, in_the_pause].map(|instant| clock.moment_at(instant));

    // Assert
    assert_eq!(moments[0].session_time, before);
    assert!(moments[0].is_running);
    assert_eq!(moments[1].session_time, at_the_pause);
    assert!(!moments[1].is_running);
    assert!(before <= at_the_pause && at_the_pause <= at_the_end);
}

#[test]
fn moment_at_when_the_instant_lies_before_the_session_should_return_zero() {
    // Arrange
    let before = Instant::now();
    let clock = SessionClock::start();

    // Act
    let moment = clock.moment_at(before);

    // Assert
    assert_eq!(moment.session_time, Duration::ZERO);
}

#[test]
fn moment_at_when_there_were_very_many_pauses_should_keep_the_order_of_times() {
    // Arrange
    let clock = SessionClock::start();
    let begin = Instant::now();
    let pauses: Vec<Duration> = (0..5_000)
        .map(|_| {
            let time = clock.pause();
            clock.resume();
            time
        })
        .collect();

    // Act
    let oldest = clock.moment_at(begin);

    // Assert
    assert!(pauses.is_sorted());
    assert!(oldest.session_time <= clock.session_time());
    assert!(clock.state.timeline.lock().stretches.len() < 5_000);
}

#[test]
fn wait_for_change_when_the_clock_is_paused_meanwhile_should_return_before_the_deadline() {
    // Arrange
    let clock = SessionClock::start();
    let seen = clock.change_count();
    let deadline = Instant::now() + Duration::from_secs(600);
    let waiting = clock.clone();
    let waiter = thread::spawn(move || waiting.wait_for_change(seen, deadline));

    // Act
    clock.pause();
    let changes = waiter.join().expect("the waiting thread does not panic");

    // Assert
    assert!(changes > seen);
    assert!(Instant::now() < deadline);
}
