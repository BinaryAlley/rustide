//! The [`ClientRun`] type.

use std::{
    io::{self, Read},
    process::ExitStatus,
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use rustide_platform::ProcessTree;

use crate::{
    ContainerEngineClient,
    clean_text::{ERROR_LINE_LIMIT, clean_lines},
    error::EngineError,
    running_client::{RunningClient, end},
};

/// How long the other output of a client is waited for that was ended because it printed too much. It closes with the client, unless a program that the client
/// left behind holds it open.
const CUT_OUTPUT_WAIT: Duration = Duration::from_secs(10);

/// One run of the container engine's client: which programs to try, with which arguments, and what it is kept to (CONTAINERS-010).
#[derive(Debug, Clone)]
pub(crate) struct ClientRun {
    /// The client programs, of which the first that can be started is used (CONTAINERS-011).
    pub(crate) clients: Vec<ContainerEngineClient>,
    /// The arguments, which the program gets as a list and never as a command line of a shell.
    pub(crate) arguments: Vec<String>,
    /// How long the client may run before it is ended (CONTAINERS-110).
    pub(crate) time_limit: Duration,
    /// How many bytes of the client's output are read (CONTAINERS-111).
    pub(crate) output_limit: usize,
    /// How many bytes of the client's error output are read (CONTAINERS-111).
    pub(crate) error_limit: usize,
    /// Whether what was read is kept when the client prints more than is read, as for a log, instead of failing.
    pub(crate) keeps_cut_output: bool,
}

/// What a client printed before it ended well.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ClientOutput {
    /// Its output.
    pub(crate) output: Vec<u8>,
    /// Its error output.
    pub(crate) error_output: Vec<u8>,
    /// Whether it printed more than was read, so that it was ended and the outputs are cut off.
    pub(crate) was_cut: bool,
}

/// What one of the threads that watch a client found out.
enum ClientPart {
    /// What the client printed, and whether that was more than is read.
    Output(Vec<u8>, bool),
    /// What the client printed as its error output, and whether that was more than is read.
    ErrorOutput(Vec<u8>, bool),
    /// How the client ended, if the operating system could tell.
    Ended(Option<ExitStatus>),
}

impl ClientRun {
    /// Runs the client and returns what it printed. Blocks until the client has ended or was ended, so it is called on a thread of its own (CONTAINERS-015).
    /// `running` lets another thread end the client meanwhile.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NoClient`] or [`EngineError::NoNamedClient`] when no client can be started, [`EngineError::TimedOut`] when the client was
    /// ended because it took too long, [`EngineError::TooMuchOutput`] when it was ended because it printed too much, and [`EngineError::Failed`] with its error
    /// text when it ended with an error code, was ended from outside or was ended through `running`.
    pub(crate) fn finish(&self, running: &RunningClient) -> Result<ClientOutput, EngineError> {
        let (program, parts) = self.start(running)?;
        // Starting a program can take long on a busy machine. That is not the client's time, which counts from when it runs (CONTAINERS-110).
        let mut deadline = Instant::now() + self.time_limit;
        let (mut output, mut error_output, mut status) = (None, None, None);
        let mut was_cut = false;
        while output.is_none() || error_output.is_none() || (status.is_none() && !was_cut) {
            let mut is_beyond = false;
            match parts.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(ClientPart::Output(bytes, is_too_much)) => {
                    is_beyond = is_too_much;
                    output = Some(bytes);
                }
                Ok(ClientPart::ErrorOutput(bytes, is_too_much)) => {
                    is_beyond = is_too_much;
                    error_output = Some(bytes);
                }
                Ok(ClientPart::Ended(ended)) => status = Some(ended),
                Err(RecvTimeoutError::Timeout) if was_cut => break,
                Err(RecvTimeoutError::Timeout) => {
                    end(&program);
                    return Err(EngineError::TimedOut);
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if is_beyond && !was_cut {
                // The client was ended, which closes its other output, so that what it printed there arrives as well.
                was_cut = true;
                if !self.keeps_cut_output {
                    break;
                }
                deadline = deadline.min(Instant::now() + CUT_OUTPUT_WAIT);
            }
        }
        let (output, error_output) = (output.unwrap_or_default(), error_output.unwrap_or_default());
        match (was_cut, status.flatten()) {
            (true, _) if self.keeps_cut_output => Ok(ClientOutput { output, error_output, was_cut }),
            (true, _) => Err(EngineError::TooMuchOutput),
            (false, Some(ended)) if ended.success() => Ok(ClientOutput { output, error_output, was_cut }),
            (false, Some(_) | None) => Err(EngineError::Failed { client_error: clean_lines(&String::from_utf8_lossy(&error_output), ERROR_LINE_LIMIT) }),
        }
    }

    /// Starts the first client that can be started, and the threads that read what it prints and wait for its end.
    fn start(&self, running: &RunningClient) -> Result<(Arc<ProcessTree>, mpsc::Receiver<ClientPart>), EngineError> {
        let arguments: Vec<&str> = self.arguments.iter().map(String::as_str).collect();
        for client in self.clients.iter().filter(|client| !client.is_missing()).filter_map(ContainerEngineClient::found) {
            match running.start(&mut client.command(&arguments)) {
                Ok((program, streams)) => {
                    let (sender, parts) = mpsc::channel();
                    let (output_limit, error_limit) = (self.output_limit, self.error_limit);
                    let (printing, complaining) = (Arc::clone(&program), Arc::clone(&program));
                    watch("container client output", &sender, move || {
                        let (bytes, is_too_much) = read_limited(streams.stdout, output_limit, &printing);
                        ClientPart::Output(bytes, is_too_much)
                    });
                    watch("container client errors", &sender, move || {
                        let (bytes, is_too_much) = read_limited(streams.stderr, error_limit, &complaining);
                        ClientPart::ErrorOutput(bytes, is_too_much)
                    });
                    let waiting = Arc::clone(&program);
                    watch("container client end", &sender, move || ClientPart::Ended(waiting.wait().ok()));
                    return Ok((program, parts));
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(EngineError::Failed { client_error: String::new() }),
                Err(error) => tracing::debug!(%error, ?client, "a container engine client could not be started"),
            }
        }
        Err(ContainerEngineClient::missing(&self.clients))
    }
}

/// Runs `work` on a thread of its own called `name` and sends what it finds out to `sender`.
fn watch(name: &str, sender: &Sender<ClientPart>, work: impl FnOnce() -> ClientPart + Send + 'static) {
    let sender = sender.clone();
    let spawned = thread::Builder::new().name(name.to_owned()).spawn(move || {
        let _is_wanted: bool = sender.send(work()).is_ok();
    });
    if let Err(error) = spawned {
        tracing::error!(%error, "the container engine's client cannot be watched because no thread could be started");
    }
}

/// Reads `stream`, an output of `program`, to its end, but at most `limit` bytes, and returns them with whether there were more. When there were, `program` is
/// ended: it may be waiting for somebody to read the rest, which nobody does.
fn read_limited(stream: Option<impl Read>, limit: usize, program: &ProcessTree) -> (Vec<u8>, bool) {
    let mut bytes = Vec::new();
    let Some(mut stream) = stream else { return (bytes, false) };
    let one_more = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    if let Err(error) = stream.by_ref().take(one_more).read_to_end(&mut bytes) {
        tracing::debug!(%error, "the container engine's client could not be read to its end");
    }
    let is_too_much = bytes.len() > limit;
    if is_too_much {
        // The stream is still open here. A client whose output closes first writes about that to its error output, which would look like its container's.
        end(program);
    }
    bytes.truncate(limit);
    (bytes, is_too_much)
}

#[cfg(test)]
#[path = "../tests/unit/client_run.rs"]
mod tests;
