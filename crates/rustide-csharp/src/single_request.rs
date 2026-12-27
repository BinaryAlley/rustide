//! The [`SingleRequest`] type.

use std::{
    future::Future,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use parking_lot::Mutex;
use rustide_host_protocol::MessageFromHost;
use rustide_workspace::{PendingResponse, WorkspaceError};

/// The place of a kind of request of which at most one is under way for all documents: a new one cancels the one before it (QUICKACT-026).
#[derive(Debug, Clone, Default)]
pub(crate) struct SingleRequest(Arc<Mutex<RequestUnderWay>>);

/// The request that has the place.
#[derive(Debug, Default)]
struct RequestUnderWay {
    /// The number of the request that was started last.
    number: u64,
    /// The request, until it is answered or given up.
    pending: Option<PendingResponse>,
    /// Wakes whoever waits for it.
    waker: Option<Waker>,
}

/// The answer to a request that was started with [`SingleRequest::start`], or `None` when a later one has taken its place. Dropping it before it is ready
/// cancels the request.
#[derive(Debug)]
pub(crate) struct SingleAnswer {
    /// Where the request is.
    place: SingleRequest,
    /// The number of the request.
    number: u64,
}

impl SingleRequest {
    /// Cancels the request that is under way, if there is one, and then sends another with `send`.
    pub(crate) fn start(&self, send: impl FnOnce() -> PendingResponse) -> SingleAnswer {
        let (number, before, waker) = {
            let mut place = self.0.lock();
            place.number = place.number.wrapping_add(1);
            (place.number, place.pending.take(), place.waker.take())
        };
        // Dropping it tells the host, so it happens before the new one is sent, and without the lock.
        drop(before);
        if let Some(waiting) = waker {
            waiting.wake();
        }
        let pending = send();
        let outdated = {
            let mut place = self.0.lock();
            if place.number == number { place.pending.replace(pending) } else { Some(pending) }
        };
        drop(outdated);
        SingleAnswer { place: self.clone(), number }
    }
}

impl Drop for SingleAnswer {
    fn drop(&mut self) {
        let given_up = {
            let mut place = self.place.0.lock();
            if place.number == self.number { place.pending.take() } else { None }
        };
        drop(given_up);
    }
}

impl Future for SingleAnswer {
    type Output = Option<Result<MessageFromHost, WorkspaceError>>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut place = self.place.0.lock();
        if place.number != self.number {
            return Poll::Ready(None);
        }
        let Some(pending) = place.pending.as_mut() else { return Poll::Ready(None) };
        match Pin::new(pending).poll(context) {
            Poll::Ready(answer) => {
                place.pending = None;
                Poll::Ready(Some(answer))
            }
            Poll::Pending => {
                place.waker = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/single_request.rs"]
mod tests;
