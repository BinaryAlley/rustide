//! The [`StopSignal`] type, and waiting for the first of two things: [`first_of`].

use std::{
    cell::RefCell,
    convert::Infallible,
    future::{Future, poll_fn},
    pin::pin,
    rc::Rc,
    task::Poll,
};

use async_channel::{Receiver, Sender};

/// Why work in the background stops before its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StopReason {
    /// Somebody gave it up, or what it was for is gone.
    Cancelled,
    /// It may not go on, and this is the sentence that says why.
    Refused(String),
}

/// Tells work in the background that it has to stop. Clones belong together: one goes with the work, and another one stays with whoever stops it.
#[derive(Debug, Clone)]
pub(crate) struct StopSignal {
    /// Whether it may be stopped, and why it was.
    state: Rc<RefCell<StopState>>,
    /// Closes the channel when the work has to stop.
    sender: Sender<Infallible>,
    /// Wakes the work when the channel is closed.
    receiver: Receiver<Infallible>,
}

/// What a [`StopSignal`] knows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StopState {
    /// The work goes on and can be stopped.
    Open,
    /// It has to stop for this reason, which is the first one that there was.
    Stopped(StopReason),
    /// It is too late to stop it.
    TooLate,
}

impl StopSignal {
    /// Creates the signal of work that has not begun.
    pub(crate) fn new() -> Self {
        let (sender, receiver) = async_channel::bounded(1);
        Self { state: Rc::new(RefCell::new(StopState::Open)), sender, receiver }
    }

    /// Lets the work stop because of `reason`, and returns whether it stops: not when it is too late. A reason that was given before stays.
    pub(crate) fn stop(&self, reason: StopReason) -> bool {
        let mut state = self.state.borrow_mut();
        if *state == StopState::Open {
            *state = StopState::Stopped(reason);
            self.sender.close();
        }
        *state != StopState::TooLate
    }

    /// Says that the work can no longer be stopped from now on.
    ///
    /// # Errors
    ///
    /// Returns why it has to stop, if it has to already.
    pub(crate) fn pass_last_moment(&self) -> Result<(), StopReason> {
        self.check()?;
        *self.state.borrow_mut() = StopState::TooLate;
        Ok(())
    }

    /// Checks that the work may go on.
    ///
    /// # Errors
    ///
    /// Returns why it has to stop.
    pub(crate) fn check(&self) -> Result<(), StopReason> {
        match &*self.state.borrow() {
            StopState::Stopped(reason) => Err(reason.clone()),
            StopState::Open | StopState::TooLate => Ok(()),
        }
    }

    /// Waits for `work`, or gives it up as soon as it has to stop.
    ///
    /// # Errors
    ///
    /// Returns why it has to stop.
    pub(crate) async fn or_stopped<T>(&self, work: impl Future<Output = T>) -> Result<T, StopReason> {
        // The channel never has a message, so this ends when it is closed and not before.
        let _stopped = match first_of(self.receiver.recv(), work).await {
            First::Second(done) => return Ok(done),
            First::First(stopped) => stopped,
        };
        self.check()?;
        Err(StopReason::Cancelled)
    }
}

/// Which of two things happened first, with what it returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum First<A, B> {
    /// The first one. It counts when both were there.
    First(A),
    /// The second one.
    Second(B),
}

/// Waits until `first` or `second` has ended, and drops the other one.
pub(crate) async fn first_of<A, B>(first: impl Future<Output = A>, second: impl Future<Output = B>) -> First<A, B> {
    let (mut first, mut second) = (pin!(first), pin!(second));
    poll_fn(|task| {
        if let Poll::Ready(done) = first.as_mut().poll(task) {
            return Poll::Ready(First::First(done));
        }
        second.as_mut().poll(task).map(First::Second)
    })
    .await
}

#[cfg(test)]
#[path = "../tests/unit/stop_signal.rs"]
mod tests;
