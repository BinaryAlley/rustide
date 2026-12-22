//! The [`RunningRead`] type.

use std::{sync::Arc, thread};

use async_channel::Receiver;

use crate::{
    client_run::{ClientOutput, ClientRun},
    error::EngineError,
    running_client::{EndOnDrop, RunningClient},
};

/// A run of the client that goes on in a thread of its own, and where its answer arrives (CONTAINERS-015).
#[derive(Debug)]
pub(crate) struct RunningRead<Answer> {
    /// Where the answer arrives, once.
    result: Receiver<Result<Answer, EngineError>>,
    /// What ends the client when nobody waits for the answer any more. An action has none: it is never given up (CONTAINERS-118).
    _guard: Option<EndOnDrop>,
}

impl<Answer: Send + 'static> RunningRead<Answer> {
    /// Starts `run` in a thread called `thread_name`, where `read` makes the answer of what the client printed. When `is_ended_when_dropped`, the client is
    /// ended by force as soon as this value is dropped (CONTAINERS-014).
    pub(crate) fn start(
        thread_name: &str,
        run: ClientRun,
        is_ended_when_dropped: bool,
        read: impl FnOnce(ClientOutput) -> Result<Answer, EngineError> + Send + 'static,
    ) -> Self {
        let (sender, result) = async_channel::bounded(1);
        let running = Arc::new(RunningClient::default());
        let in_thread = Arc::clone(&running);
        let spawned = thread::Builder::new().name(thread_name.to_owned()).spawn(move || {
            let answer = run.finish(&in_thread).and_then(read);
            if sender.send_blocking(answer).is_err() {
                tracing::debug!("the container engine's client answered after nobody waited for it any more");
            }
        });
        if let Err(error) = spawned {
            // The sender is gone with the closure, so whoever waits is told that the client failed.
            tracing::error!(%error, "the container engine's client cannot be run because no thread could be started");
        }
        Self { result, _guard: is_ended_when_dropped.then(|| EndOnDrop::new(running)) }
    }

    /// Creates a read that has failed already with `error`, without any program.
    pub(crate) fn failed(error: EngineError) -> Self {
        let (sender, result) = async_channel::bounded(1);
        if sender.try_send(Err(error)).is_err() {
            tracing::error!("a channel with room for one answer did not take it");
        }
        Self { result, _guard: None }
    }

    /// Waits for the answer. A client that could not be run at all counts as one that failed.
    pub(crate) async fn answer(self) -> Result<Answer, EngineError> {
        self.result.recv().await.unwrap_or_else(|_| Err(EngineError::Failed { client_error: String::new() }))
    }
}
