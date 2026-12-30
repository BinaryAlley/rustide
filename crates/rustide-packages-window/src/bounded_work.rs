//! Doing many things at the same time, but not all of them at once (NUGET-102).

use std::{
    future::{Future, poll_fn},
    mem,
    pin::{Pin, pin},
    task::Poll,
};

use async_channel::Receiver;

/// How many projects are asked about at the same time. The host works on eight requests, so that others find room beside them.
pub(crate) const PROJECTS_AT_ONCE: usize = 6;

/// Does each of `works`, at most `limit` at the same time, and returns what comes of them, in their order. A limit of zero counts as one.
///
/// # Errors
///
/// Returns the first failure. What has not ended by then is given up, and what has not begun never begins.
pub(crate) async fn try_bounded<Output, Failure, Work>(works: Vec<Work>, limit: usize) -> Result<Vec<Output>, Failure>
where
    Work: Future<Output = Result<Output, Failure>>,
{
    let mut waiting = works.into_iter().enumerate();
    let mut running: Vec<(usize, Pin<Box<Work>>)> = Vec::new();
    let mut ended: Vec<(usize, Output)> = Vec::new();
    poll_fn(move |task_context| {
        loop {
            let room = limit.max(1).saturating_sub(running.len());
            running.extend(waiting.by_ref().take(room).map(|(place, work)| (place, Box::pin(work))));
            let ended_before = ended.len();
            for (place, mut work) in mem::take(&mut running) {
                match work.as_mut().poll(task_context) {
                    Poll::Ready(Ok(output)) => ended.push((place, output)),
                    Poll::Ready(Err(failure)) => return Poll::Ready(Err(failure)),
                    Poll::Pending => running.push((place, work)),
                }
            }
            if running.is_empty() && waiting.len() == 0 {
                ended.sort_by_key(|(place, _)| *place);
                return Poll::Ready(Ok(mem::take(&mut ended).into_iter().map(|(_, output)| output).collect()));
            }
            // What has ended makes room for the next one, which has to be polled once before it can wake anything.
            if ended.len() == ended_before {
                return Poll::Pending;
            }
        }
    })
    .await
}

/// Waits for `work`, or until `closing` closes, which gives `None`. `work` is given up then.
pub(crate) async fn until_closed<Output>(closing: &Receiver<()>, work: impl Future<Output = Output>) -> Option<Output> {
    let mut closed = pin!(closing.recv());
    let mut working = pin!(work);
    poll_fn(|task_context| {
        if closed.as_mut().poll(task_context).is_ready() {
            return Poll::Ready(None);
        }
        working.as_mut().poll(task_context).map(Some)
    })
    .await
}

#[cfg(test)]
#[path = "../tests/unit/bounded_work.rs"]
mod tests;
