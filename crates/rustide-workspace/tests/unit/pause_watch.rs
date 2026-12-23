//! Unit tests for [`PauseWatch`].

use std::{
    pin::pin,
    task::{Context, Poll, Waker},
};

use crate::pause_watch::PauseWatch;

/// Covers DEBUGRUN-027: while the pause lasts, what was asked about it is waited for.
#[test]
fn ended_when_the_pause_lasts_should_wait() {
    // Arrange
    let watch = PauseWatch::new();
    let mut ended = pin!(watch.ended());

    // Act
    let polled = ended.as_mut().poll(&mut Context::from_waker(Waker::noop()));

    // Assert
    assert_eq!(polled, Poll::Pending);
}

/// Covers DEBUGRUN-027: what is asked about a pause that is over already is not waited for at all.
#[test]
fn ended_when_the_pause_is_over_should_return_at_once() {
    // Arrange
    let watch = PauseWatch::new();
    watch.end();
    let mut ended = pin!(watch.ended());

    // Act
    let polled = ended.as_mut().poll(&mut Context::from_waker(Waker::noop()));

    // Assert
    assert_eq!(polled, Poll::Ready(()));
}

/// Covers DEBUGRUN-027: every copy of the watch tells of the same pause, so one word of the session reaches every answer that waits.
#[test]
fn end_when_a_copy_is_waited_on_should_end_the_wait() {
    // Arrange
    let watch = PauseWatch::new();
    let copy = watch.clone();
    let mut ended = pin!(copy.ended());
    let before = ended.as_mut().poll(&mut Context::from_waker(Waker::noop()));

    // Act
    watch.end();

    // Assert
    let afterwards = ended.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert_eq!((before, afterwards), (Poll::Pending, Poll::Ready(())));
}

#[test]
fn end_when_the_pause_is_over_already_should_change_nothing() {
    // Arrange
    let watch = PauseWatch::new();
    watch.end();

    // Act
    watch.end();

    // Assert
    let mut ended = pin!(watch.ended());
    assert_eq!(ended.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(()));
}
