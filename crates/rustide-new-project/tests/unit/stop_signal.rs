//! Unit tests for [`StopSignal`] and [`first_of`].

use std::{
    future::{Future, pending, ready},
    pin::pin,
    task::{Context, Poll, Waker},
};

use crate::stop_signal::{First, StopReason, StopSignal, first_of};

/// Returns what `work` has returned when it was asked once, or `None` when it goes on.
fn now<T>(work: impl Future<Output = T>) -> Option<T> {
    match pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => Some(done),
        Poll::Pending => None,
    }
}

/// Covers NEWPROJ-096 and NEWPROJ-098: the first reason counts, and it reaches work that waits and work that begins later, through every clone.
#[test]
fn stop_when_the_work_goes_on_should_end_it_with_the_first_reason() {
    // Arrange
    let signal = StopSignal::new();
    let kept = signal.clone();
    let before = (signal.check(), now(signal.or_stopped(ready(1))), now(signal.or_stopped(pending::<()>())));

    // Act
    let stops = [kept.stop(StopReason::Refused("not any more".to_owned())), kept.stop(StopReason::Cancelled)];

    // Assert
    let refused = || StopReason::Refused("not any more".to_owned());
    assert_eq!(before, (Ok(()), Some(Ok(1)), None));
    assert_eq!(stops, [true, true]);
    assert_eq!((signal.check(), signal.pass_last_moment()), (Err(refused()), Err(refused())));
    assert_eq!(now(signal.or_stopped(pending::<()>())), Some(Err(refused())));
    assert_eq!(now(signal.or_stopped(ready(1))), Some(Err(refused())), "what is there at the same moment does not count any more");
}

/// Covers NEWPROJ-096: after the last moment nothing stops the work.
#[test]
fn stop_when_the_last_moment_has_passed_should_say_so_and_stop_nothing() {
    // Arrange
    let signal = StopSignal::new();
    let passed = signal.pass_last_moment();

    // Act
    let is_stopped = signal.stop(StopReason::Cancelled);

    // Assert
    assert_eq!((passed, is_stopped, signal.check()), (Ok(()), false, Ok(())));
    assert_eq!((now(signal.or_stopped(ready(1))), now(signal.or_stopped(pending::<()>()))), (Some(Ok(1)), None));
}

/// Whichever is there first counts, and the first one when both are.
#[test]
fn first_of_when_one_has_ended_should_return_what_it_returned() {
    // Act
    let ended =
        [now(first_of(ready(1), pending())), now(first_of(pending(), ready(2))), now(first_of(ready(1), ready(2))), now(first_of(pending(), pending()))];

    // Assert
    assert_eq!(ended, [Some(First::First(1)), Some(First::Second(2)), Some(First::First(1)), None]);
}
