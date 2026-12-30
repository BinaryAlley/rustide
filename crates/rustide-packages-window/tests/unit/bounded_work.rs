//! Unit tests for [`try_bounded`].

use std::{
    cell::Cell,
    pin::pin,
    task::{Context, Waker},
};

use super::*;

/// Counts what runs at the same time, and the most that ever did.
#[derive(Default)]
struct Counter {
    /// How many run now.
    running: Cell<usize>,
    /// The most that ever ran.
    most: Cell<usize>,
    /// How many have begun.
    begun: Cell<usize>,
}

impl Counter {
    /// Returns a work that takes `turns` turns and then ends as `outcome` says.
    async fn work(&self, turns: usize, outcome: Result<usize, String>) -> Result<usize, String> {
        self.running.set(self.running.get() + 1);
        self.begun.set(self.begun.get() + 1);
        self.most.set(self.most.get().max(self.running.get()));
        let mut left = turns;
        poll_fn(|_| {
            if left == 0 {
                return Poll::Ready(());
            }
            left -= 1;
            Poll::Pending
        })
        .await;
        self.running.set(self.running.get() - 1);
        outcome
    }
}

/// Polls `work` until it has ended.
fn finish<Output>(work: impl Future<Output = Output>) -> Output {
    let mut work = pin!(work);
    loop {
        if let Poll::Ready(output) = work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return output;
        }
    }
}

/// Covers NUGET-102: no more than the limit runs at the same time, and what comes of the works has their order, whichever ends first.
#[test]
fn try_bounded_when_there_are_more_works_than_the_limit_should_keep_to_it_and_to_the_order() {
    // Arrange
    let counter = Counter::default();
    let works = (0..10).map(|place| counter.work(10 - place, Ok(place))).collect();

    // Act
    let outcome = finish(try_bounded(works, 3));

    // Assert
    assert_eq!(outcome, Ok((0..10).collect()));
    assert_eq!(counter.most.get(), 3);
}

/// Covers NUGET-098: after a failure nothing else begins.
#[test]
fn try_bounded_when_one_fails_should_return_that_and_begin_nothing_more() {
    // Arrange
    let counter = Counter::default();
    let works = (0..10).map(|place| counter.work(1, if place == 1 { Err("broken".to_owned()) } else { Ok(place) })).collect();

    // Act
    let outcome = finish(try_bounded(works, 2));

    // Assert
    assert_eq!(outcome, Err("broken".to_owned()));
    assert_eq!(counter.begun.get(), 2);
}

/// Covers NUGET-102.
#[test]
fn try_bounded_when_there_is_nothing_to_do_should_end_at_once() {
    // Arrange
    let counter = Counter::default();
    let works: Vec<_> = (0..0).map(|place| counter.work(1, Ok(place))).collect();

    // Act
    let outcome = finish(try_bounded(works, 0));

    // Assert
    assert_eq!(outcome, Ok(Vec::new()));
}
